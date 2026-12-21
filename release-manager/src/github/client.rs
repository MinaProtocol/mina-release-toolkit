use std::env;
use std::process::Command;
use std::time::Duration;

use reqwest::{Client, Method, RequestBuilder, StatusCode, Url};
use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::http_api::ApiFailure;

use super::config::{API_VERSION, GH_TOKEN_ENV, GITHUB_TOKEN_ENV, USER_AGENT};
use super::{
    EnvironmentPublicKey, GithubError, Repository, SealedSecret, SecretMetadata, WorkflowDispatch,
    WorkflowRun, WorkflowRunList,
};

/// Longest a single request may take, so a stalled connection cannot keep
/// the secret stored.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// How many recent runs to read when looking for a new one.
const RUNS_PER_PAGE: &str = "30";

/// Media type of JSON answers.
const JSON: &str = "application/vnd.github+json";

/// Media type that returns a file's contents as they are.
const RAW: &str = "application/vnd.github.raw+json";

/// Client for the GitHub REST API, authenticated with one token.
pub struct GithubClient {
    http: Client,
    api_url: Url,
    token: String,
}

impl GithubClient {
    pub fn new(api_url: &str, token: impl Into<String>) -> Result<Self, GithubError> {
        let invalid = || GithubError::InvalidApiUrl(api_url.to_string());
        let api_url = Url::parse(api_url).map_err(|_| invalid())?;
        if api_url.cannot_be_a_base() {
            return Err(invalid());
        }
        let http = Client::builder()
            .user_agent(USER_AGENT)
            .timeout(REQUEST_TIMEOUT)
            .build()?;
        Ok(Self {
            http,
            api_url,
            token: token.into(),
        })
    }

    /// A client with the token from `GH_TOKEN`, or else `GITHUB_TOKEN`, or
    /// else the `gh` CLI's login (`gh auth token`).
    pub fn from_env(api_url: &str) -> Result<Self, GithubError> {
        let token = find_token(|name| env::var(name).ok(), gh_auth_token)?;
        Self::new(api_url, token)
    }

    /// The text of the file at `path` on the repository's default branch,
    /// or `None` when there is no such file.
    pub async fn file_text(
        &self,
        repo: &Repository,
        path: &str,
    ) -> Result<Option<String>, GithubError> {
        let mut segments = vec!["contents"];
        segments.extend(path.split('/'));
        let url = self.repo_url(repo, &segments)?;
        let response = self
            .request_accepting(Method::GET, url.clone(), RAW)
            .send()
            .await?;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        let response = ApiFailure::check(&Method::GET, &url, response).await?;
        Ok(Some(response.text().await?))
    }

    pub async fn environment_public_key(
        &self,
        repo: &Repository,
        environment: &str,
    ) -> Result<EnvironmentPublicKey, GithubError> {
        let url = self.environment_url(repo, environment, &["secrets", "public-key"])?;
        self.get_json(url).await
    }

    /// The secret's metadata, or `None` when the environment has no such
    /// secret.
    pub async fn environment_secret(
        &self,
        repo: &Repository,
        environment: &str,
        name: &str,
    ) -> Result<Option<SecretMetadata>, GithubError> {
        let url = self.environment_url(repo, environment, &["secrets", name])?;
        let response = self.request(Method::GET, url.clone()).send().await?;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        let response = ApiFailure::check(&Method::GET, &url, response).await?;
        Ok(Some(response.json().await?))
    }

    pub async fn put_environment_secret(
        &self,
        repo: &Repository,
        environment: &str,
        name: &str,
        sealed: &SealedSecret,
    ) -> Result<(), GithubError> {
        let url = self.environment_url(repo, environment, &["secrets", name])?;
        self.send_json(Method::PUT, url, sealed).await
    }

    /// Deletes the secret. A secret that is already gone is not an error.
    pub async fn delete_environment_secret(
        &self,
        repo: &Repository,
        environment: &str,
        name: &str,
    ) -> Result<(), GithubError> {
        let url = self.environment_url(repo, environment, &["secrets", name])?;
        let response = self.request(Method::DELETE, url.clone()).send().await?;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(());
        }
        ApiFailure::check(&Method::DELETE, &url, response).await?;
        Ok(())
    }

    /// The most recent `workflow_dispatch` runs of `workflow` on `branch`.
    pub async fn workflow_runs(
        &self,
        repo: &Repository,
        workflow: &str,
        branch: &str,
    ) -> Result<Vec<WorkflowRun>, GithubError> {
        let mut url = self.repo_url(repo, &["actions", "workflows", workflow, "runs"])?;
        url.query_pairs_mut()
            .append_pair("event", "workflow_dispatch")
            .append_pair("branch", branch)
            .append_pair("per_page", RUNS_PER_PAGE);
        let list: WorkflowRunList = self.get_json(url).await?;
        Ok(list.workflow_runs)
    }

    pub async fn dispatch_workflow(
        &self,
        repo: &Repository,
        workflow: &str,
        dispatch: &WorkflowDispatch,
    ) -> Result<(), GithubError> {
        let url = self.repo_url(repo, &["actions", "workflows", workflow, "dispatches"])?;
        self.send_json(Method::POST, url, dispatch).await
    }

    pub async fn workflow_run(
        &self,
        repo: &Repository,
        run_id: u64,
    ) -> Result<WorkflowRun, GithubError> {
        let url = self.repo_url(repo, &["actions", "runs", &run_id.to_string()])?;
        self.get_json(url).await
    }

    pub async fn cancel_workflow_run(
        &self,
        repo: &Repository,
        run_id: u64,
    ) -> Result<(), GithubError> {
        let url = self.repo_url(repo, &["actions", "runs", &run_id.to_string(), "cancel"])?;
        let response = self.request(Method::POST, url.clone()).send().await?;
        ApiFailure::check(&Method::POST, &url, response).await?;
        Ok(())
    }

    fn repo_url(&self, repo: &Repository, rest: &[&str]) -> Result<Url, GithubError> {
        let mut segments = vec!["repos", repo.owner.as_str(), repo.name.as_str()];
        segments.extend_from_slice(rest);
        self.url(&segments)
    }

    fn environment_url(
        &self,
        repo: &Repository,
        environment: &str,
        rest: &[&str],
    ) -> Result<Url, GithubError> {
        let mut segments = vec!["environments", environment];
        segments.extend_from_slice(rest);
        self.repo_url(repo, &segments)
    }

    /// Appends `segments` to the API URL, each percent-encoded as one path
    /// segment, so no name can change the path.
    fn url(&self, segments: &[&str]) -> Result<Url, GithubError> {
        let mut url = self.api_url.clone();
        url.path_segments_mut()
            .map_err(|_| GithubError::InvalidApiUrl(self.api_url.to_string()))?
            .pop_if_empty()
            .extend(segments);
        Ok(url)
    }

    fn request(&self, method: Method, url: Url) -> RequestBuilder {
        self.request_accepting(method, url, JSON)
    }

    fn request_accepting(&self, method: Method, url: Url, accept: &str) -> RequestBuilder {
        self.http
            .request(method, url)
            .bearer_auth(&self.token)
            .header("Accept", accept)
            .header("X-GitHub-Api-Version", API_VERSION)
    }

    async fn get_json<T: DeserializeOwned>(&self, url: Url) -> Result<T, GithubError> {
        let response = self.request(Method::GET, url.clone()).send().await?;
        let response = ApiFailure::check(&Method::GET, &url, response).await?;
        Ok(response.json().await?)
    }

    async fn send_json<B: Serialize>(
        &self,
        method: Method,
        url: Url,
        body: &B,
    ) -> Result<(), GithubError> {
        let response = self
            .request(method.clone(), url.clone())
            .json(body)
            .send()
            .await?;
        ApiFailure::check(&method, &url, response).await?;
        Ok(())
    }
}

/// The first non-empty token: `GH_TOKEN`, `GITHUB_TOKEN`, then `gh_login`,
/// which is not run when a variable has one.
fn find_token(
    variable: impl Fn(&str) -> Option<String>,
    gh_login: impl FnOnce() -> Option<String>,
) -> Result<String, GithubError> {
    [GH_TOKEN_ENV, GITHUB_TOKEN_ENV]
        .iter()
        .filter_map(|name| variable(name))
        .find(|token| !token.is_empty())
        .or_else(gh_login)
        .filter(|token| !token.is_empty())
        .ok_or(GithubError::MissingToken)
}

/// The token of the `gh` CLI's login, if `gh` is installed and logged in.
fn gh_auth_token() -> Option<String> {
    let output = Command::new("gh").args(["auth", "token"]).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let token = String::from_utf8(output.stdout).ok()?;
    Some(token.trim().to_string())
}

#[cfg(test)]
mod tests {
    use wiremock::matchers::{header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;

    #[test]
    fn a_token_variable_wins_and_gh_is_not_asked() {
        let token = find_token(
            |name| (name == GITHUB_TOKEN_ENV).then(|| "from-env".to_string()),
            || panic!("gh must not run"),
        );
        assert_eq!(token.unwrap(), "from-env");
    }

    #[test]
    fn falls_back_to_the_gh_login() {
        let token = find_token(|_| Some(String::new()), || Some("from-gh".to_string()));
        assert_eq!(token.unwrap(), "from-gh");
    }

    #[test]
    fn no_token_anywhere_is_an_error() {
        assert!(matches!(
            find_token(|_| None, || Some(String::new())),
            Err(GithubError::MissingToken)
        ));
        assert!(matches!(
            find_token(|_| None, || None),
            Err(GithubError::MissingToken)
        ));
    }

    #[tokio::test]
    async fn reads_a_file_as_raw_text() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path(
                "/repos/o1-labs/mina-lightnet-docker/contents/.github/release-window.toml",
            ))
            .and(header("accept", RAW))
            .respond_with(ResponseTemplate::new(200).set_body_string("[release]\n"))
            .expect(1)
            .mount(&server)
            .await;
        let client = GithubClient::new(&server.uri(), "t").unwrap();
        let repo: Repository = "o1-labs/mina-lightnet-docker".parse().unwrap();
        let text = client
            .file_text(&repo, ".github/release-window.toml")
            .await
            .unwrap();
        assert_eq!(text.as_deref(), Some("[release]\n"));
    }

    #[tokio::test]
    async fn a_missing_file_is_none() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(404))
            .mount(&server)
            .await;
        let client = GithubClient::new(&server.uri(), "t").unwrap();
        let repo: Repository = "a/b".parse().unwrap();
        assert_eq!(client.file_text(&repo, "x/y.toml").await.unwrap(), None);
    }

    #[test]
    fn names_become_single_encoded_path_segments() {
        let client = GithubClient::new("https://api.github.com", "t").unwrap();
        let repo: Repository = "o1-labs/x".parse().unwrap();
        let url = client
            .environment_url(&repo, "docker hub/../../x", &["secrets", "A"])
            .unwrap();
        assert_eq!(
            url.path(),
            "/repos/o1-labs/x/environments/docker%20hub%2F..%2F..%2Fx/secrets/A"
        );
    }

    #[test]
    fn keeps_a_path_prefix_of_the_api_url() {
        let client = GithubClient::new("https://ghe.example/api/v3/", "t").unwrap();
        let repo: Repository = "a/b".parse().unwrap();
        let url = client.repo_url(&repo, &["actions", "runs", "7"]).unwrap();
        assert_eq!(url.path(), "/api/v3/repos/a/b/actions/runs/7");
    }

    #[test]
    fn rejects_an_api_url_that_cannot_take_a_path() {
        assert!(GithubClient::new("mailto:x@example.com", "t").is_err());
        assert!(GithubClient::new("not a url", "t").is_err());
    }
}
