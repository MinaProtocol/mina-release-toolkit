use thiserror::Error;

use super::config::{GH_TOKEN_ENV, GITHUB_TOKEN_ENV};

/// Errors of the GitHub API client.
#[derive(Error, Debug)]
pub enum GithubError {
    #[error("no GitHub token: set {} or {}", GH_TOKEN_ENV, GITHUB_TOKEN_ENV)]
    MissingToken,

    #[error("invalid repository {0:?}: expected owner/name")]
    InvalidRepository(String),

    #[error("invalid workflow input {0:?}: expected key=value")]
    InvalidWorkflowInput(String),

    #[error("invalid GitHub API URL {0:?}")]
    InvalidApiUrl(String),

    #[error("GitHub API {method} {path} returned {status}: {message}")]
    Api {
        method: String,
        path: String,
        status: u16,
        message: String,
    },

    #[error("HTTP request to GitHub failed: {0}")]
    Http(#[from] reqwest::Error),

    #[error("environment public key {key_id} is not a base64 32-byte key")]
    InvalidPublicKey { key_id: String },

    #[error("could not encrypt the secret value")]
    Seal,
}
