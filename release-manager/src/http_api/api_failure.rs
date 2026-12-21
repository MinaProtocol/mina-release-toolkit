use std::fmt;

use reqwest::{Method, Response, Url};

use super::error_body::ErrorBody;

/// A request that the API answered with an error status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiFailure {
    pub method: String,
    pub path: String,
    pub status: u16,
    pub message: String,
}

impl ApiFailure {
    /// Passes a success through; turns an error status into `ApiFailure`.
    pub async fn check(method: &Method, url: &Url, response: Response) -> Result<Response, Self> {
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }
        let text = response.text().await.unwrap_or_default();
        let message = serde_json::from_str::<ErrorBody>(&text)
            .ok()
            .and_then(ErrorBody::into_text)
            .unwrap_or(text);
        Err(Self {
            method: method.to_string(),
            path: url.path().to_string(),
            status: status.as_u16(),
            message,
        })
    }
}

impl fmt::Display for ApiFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} {} returned {}: {}",
            self.method, self.path, self.status, self.message
        )
    }
}

impl std::error::Error for ApiFailure {}
