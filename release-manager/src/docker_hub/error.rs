use thiserror::Error;

use crate::http_api::ApiFailure;

/// Errors of the Docker Hub API client.
#[derive(Error, Debug)]
pub enum DockerHubError {
    #[error("Docker Hub refused user {user:?} with this access token: check both, and that the token is active")]
    Refused { user: String },

    #[error("Docker Hub API {0}")]
    Api(#[from] ApiFailure),

    #[error("HTTP request to Docker Hub failed: {0}")]
    Http(#[from] reqwest::Error),

    #[error("invalid Docker Hub API URL {0:?}")]
    InvalidApiUrl(String),
}
