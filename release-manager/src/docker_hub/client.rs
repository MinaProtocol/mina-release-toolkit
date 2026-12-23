use std::time::Duration;

use reqwest::{Client, Method, StatusCode, Url};

use crate::http_api::ApiFailure;

use super::auth_request::AuthRequest;
use super::auth_response::AuthResponse;
use super::DockerHubError;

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

    /// Checks that `username` logs in with the personal access token
    /// `secret`. The session it gets is dropped unused.
    pub async fn check_login(&self, username: &str, secret: &str) -> Result<(), DockerHubError> {
        let url = self.url(&["v2", "auth", "token"])?;
        let body = AuthRequest {
            identifier: username,
            secret,
        };
        let response = self.http.post(url.clone()).json(&body).send().await?;
        if matches!(
            response.status(),
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN
        ) {
            return Err(DockerHubError::Refused {
                user: username.to_string(),
            });
        }
        let response = ApiFailure::check(&Method::POST, &url, response).await?;
        let auth: AuthResponse = response.json().await?;
        if auth.access_token.is_empty() {
            return Err(DockerHubError::Refused {
                user: username.to_string(),
            });
        }
        Ok(())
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

#[cfg(test)]
mod tests {
    use serde_json::json;
    use wiremock::matchers::{body_json, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;

    const USER: &str = "o1labsci";
    const SECRET: &str = "dckr_pat_test";

    async fn login_answers(status: u16) -> Result<(), DockerHubError> {
        let server = MockServer::start().await;
        let response = match status {
            200 => ResponseTemplate::new(200).set_body_json(json!({ "access_token": "jwt" })),
            // Accepted, but without a session.
            299 => ResponseTemplate::new(200).set_body_json(json!({ "access_token": "" })),
            _ => ResponseTemplate::new(status).set_body_json(json!({ "detail": "no" })),
        };
        Mock::given(method("POST"))
            .and(path("/v2/auth/token"))
            .and(body_json(json!({ "identifier": USER, "secret": SECRET })))
            .respond_with(response)
            .expect(1)
            .mount(&server)
            .await;
        DockerHubClient::new(&server.uri())
            .unwrap()
            .check_login(USER, SECRET)
            .await
    }

    #[tokio::test]
    async fn an_accepted_login_passes() {
        login_answers(200).await.unwrap();
    }

    #[tokio::test]
    async fn a_refused_login_names_the_user() {
        for status in [401, 403] {
            let error = login_answers(status).await.unwrap_err();
            assert!(
                matches!(&error, DockerHubError::Refused { user } if user == USER),
                "{status}: {error:?}"
            );
        }
    }

    #[tokio::test]
    async fn an_answer_without_a_session_is_a_refusal() {
        let error = login_answers(299).await.unwrap_err();
        assert!(matches!(error, DockerHubError::Refused { .. }), "{error:?}");
    }

    #[tokio::test]
    async fn a_server_error_is_not_taken_for_a_refusal() {
        let error = login_answers(500).await.unwrap_err();
        assert!(matches!(error, DockerHubError::Api(_)), "{error:?}");
    }

    #[test]
    fn rejects_an_api_url_that_cannot_take_a_path() {
        assert!(DockerHubClient::new("mailto:x@example.com").is_err());
    }
}
