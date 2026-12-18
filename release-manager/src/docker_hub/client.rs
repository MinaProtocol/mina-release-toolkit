use std::time::Duration;

use reqwest::{Client, Method, RequestBuilder, Url};

use crate::http_api::ApiFailure;

use super::access_token_page::AccessTokenPage;
use super::auth_request::AuthRequest;
use super::auth_response::AuthResponse;
use super::config::{MAX_PAGES, PAGE_SIZE};
use super::token_patch::TokenPatch;
use super::{AccessToken, DockerHubError, Session};

/// Longest a single request may take.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// Client for the Docker Hub API.
pub struct DockerHubClient {
    http: Client,
    api_url: Url,
}

impl DockerHubClient {
    pub fn new(api_url: &str) -> Result<Self, DockerHubError> {
        let invalid = || DockerHubError::InvalidApiUrl(api_url.to_string());
        let api_url = Url::parse(api_url).map_err(|_| invalid())?;
        if api_url.cannot_be_a_base() {
            return Err(invalid());
        }
        let http = Client::builder()
            .user_agent(crate::github::config::USER_AGENT)
            .timeout(REQUEST_TIMEOUT)
            .build()?;
        Ok(Self { http, api_url })
    }

    /// Logs in with a username and a personal access token.
    pub async fn login(&self, username: &str, secret: &str) -> Result<Session, DockerHubError> {
        let url = self.url(&["v2", "auth", "token"])?;
        let body = AuthRequest {
            identifier: username,
            secret,
        };
        let response = self.http.post(url.clone()).json(&body).send().await?;
        let response = ApiFailure::check(&Method::POST, &url, response).await?;
        let auth: AuthResponse = response.json().await?;
        Ok(Session::new(auth.access_token))
    }

    /// Every personal access token of the logged-in account.
    pub async fn access_tokens(
        &self,
        session: &Session,
    ) -> Result<Vec<AccessToken>, DockerHubError> {
        let mut tokens = Vec::new();
        for page in 1..=MAX_PAGES {
            let mut url = self.url(&["v2", "access-tokens"])?;
            url.query_pairs_mut()
                .append_pair("page", &page.to_string())
                .append_pair("page_size", &PAGE_SIZE.to_string());
            let response = self
                .authorized(Method::GET, url.clone(), session)
                .send()
                .await?;
            let response = ApiFailure::check(&Method::GET, &url, response).await?;
            let page: AccessTokenPage = response.json().await?;
            tokens.extend(page.results);
            if page.next.is_none() {
                break;
            }
        }
        Ok(tokens)
    }

    /// Switches a personal access token on or off.
    pub async fn set_active(
        &self,
        session: &Session,
        uuid: &str,
        is_active: bool,
    ) -> Result<(), DockerHubError> {
        let url = self.url(&["v2", "access-tokens", uuid])?;
        let response = self
            .authorized(Method::PATCH, url.clone(), session)
            .json(&TokenPatch { is_active })
            .send()
            .await?;
        ApiFailure::check(&Method::PATCH, &url, response).await?;
        Ok(())
    }

    fn authorized(&self, method: Method, url: Url, session: &Session) -> RequestBuilder {
        self.http.request(method, url).bearer_auth(session.bearer())
    }

    /// Appends `segments` to the API URL, each encoded as one path segment.
    fn url(&self, segments: &[&str]) -> Result<Url, DockerHubError> {
        let mut url = self.api_url.clone();
        url.path_segments_mut()
            .map_err(|_| DockerHubError::InvalidApiUrl(self.api_url.to_string()))?
            .pop_if_empty()
            .extend(segments);
        Ok(url)
    }
}
