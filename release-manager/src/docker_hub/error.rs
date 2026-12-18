use thiserror::Error;

use crate::http_api::ApiFailure;

/// Errors of the Docker Hub API client.
#[derive(Error, Debug)]
pub enum DockerHubError {
    #[error("Docker Hub API {0}")]
    Api(#[from] ApiFailure),

    #[error("HTTP request to Docker Hub failed: {0}")]
    Http(#[from] reqwest::Error),

    #[error("invalid Docker Hub API URL {0:?}")]
    InvalidApiUrl(String),

    #[error("no active Docker Hub access token is labelled {label:?}")]
    TokenNotFound { label: String },

    #[error("{count} active Docker Hub access tokens are labelled {label:?}; give the token a unique label")]
    AmbiguousLabel { label: String, count: usize },

    #[error(
        "the token labelled {label:?} is not the one that was given: it still logs in after {label:?} \
         was switched off ({})",
        if *.reactivated { "switched back on" } else { "COULD NOT SWITCH IT BACK ON: do it in Docker Hub" }
    )]
    LabelNamesAnotherToken { label: String, reactivated: bool },

    #[error("could not confirm that the token labelled {label:?} is switched off: {source}")]
    Unconfirmed {
        label: String,
        #[source]
        source: Box<DockerHubError>,
    },
}

impl DockerHubError {
    /// Whether Docker Hub refused the credential: what a login with a
    /// switched-off token gets.
    pub fn is_refused_credential(&self) -> bool {
        matches!(self, Self::Api(failure) if matches!(failure.status, 401 | 403))
    }
}
