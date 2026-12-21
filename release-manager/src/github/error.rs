use thiserror::Error;

use super::config::{GH_TOKEN_ENV, GITHUB_TOKEN_ENV};
use crate::http_api::ApiFailure;

/// Errors of the GitHub API client.
#[derive(Error, Debug)]
pub enum GithubError {
    #[error(
        "no GitHub token: set {} or {}, or log in with `gh auth login`",
        GH_TOKEN_ENV,
        GITHUB_TOKEN_ENV
    )]
    MissingToken,

    #[error("invalid repository {0:?}: expected owner/name")]
    InvalidRepository(String),

    #[error("invalid workflow input {0:?}: expected key=value")]
    InvalidWorkflowInput(String),

    #[error("invalid GitHub API URL {0:?}")]
    InvalidApiUrl(String),

    #[error("GitHub API {0}")]
    Api(#[from] ApiFailure),

    #[error("HTTP request to GitHub failed: {0}")]
    Http(#[from] reqwest::Error),

    #[error("environment public key {key_id} is not a base64 32-byte key")]
    InvalidPublicKey { key_id: String },

    #[error("could not encrypt the secret value")]
    Seal,
}
