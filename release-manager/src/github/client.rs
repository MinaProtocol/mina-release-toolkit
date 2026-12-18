use std::env;

use reqwest::{Client, Method, RequestBuilder, Response, StatusCode, Url};
use serde::de::DeserializeOwned;
use serde::Serialize;

use super::api_error_body::ApiErrorBody;
use super::config::{API_VERSION, GH_TOKEN_ENV, GITHUB_TOKEN_ENV, USER_AGENT};
use super::{
    EnvironmentPublicKey, GithubError, Repository, SealedSecret, SecretMetadata, WorkflowDispatch,
    WorkflowRun, WorkflowRunList,
};

/// How many recent runs to read when looking for a new one.
const RUNS_PER_PAGE: &str = "30";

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
        let http = Client::builder().user_agent(USER_AGENT).build()?;
        Ok(Self {
            http,
            api_url,
            token: token.into(),
        })
    }

    /// A client with the token from `GH_TOKEN`, or else `GITHUB_TOKEN`.
    pub fn from_env(api_url: &str) -> Result<Self, GithubError> {
        let token = [GH_TOKEN_ENV, GITHUB_TOKEN_ENV]
            .iter()
            .filter_map(|name| env::var(name).ok())
            .find(|token| !token.is_empty())
            .ok_or(GithubError::MissingToken)?;
        Self::new(api_url, token)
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
        let response = Self::check(Method::GET, &url, response).await?;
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
        Self::check(Method::DELETE, &url, response).await?;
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
        Self::check(Method::POST, &url, response).await?;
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
        self.http
            .request(method, url)
            .bearer_auth(&self.token)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", API_VERSION)
    }

    async fn get_json<T: DeserializeOwned>(&self, url: Url) -> Result<T, GithubError> {
        let response = self.request(Method::GET, url.clone()).send().await?;
        let response = Self::check(Method::GET, &url, response).await?;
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
        Self::check(method, &url, response).await?;
        Ok(())
    }

    /// Turns an error status into `GithubError::Api`, with GitHub's message.
    async fn check(method: Method, url: &Url, response: Response) -> Result<Response, GithubError> {
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }
        let text = response.text().await.unwrap_or_default();
        let message = serde_json::from_str::<ApiErrorBody>(&text)
            .map(|body| body.message)
            .unwrap_or(text);
        Err(GithubError::Api {
            method: method.to_string(),
            path: url.path().to_string(),
            status: status.as_u16(),
            message,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
