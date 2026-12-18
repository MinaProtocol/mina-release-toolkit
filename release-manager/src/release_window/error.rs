use thiserror::Error;

use crate::github::{GithubError, RunConclusion};

/// Errors of a release window.
#[derive(Error, Debug)]
pub enum ReleaseWindowError {
    #[error(transparent)]
    Github(#[from] GithubError),

    #[error("could not read the secret value: {0}")]
    ReadSecret(#[source] std::io::Error),

    #[error("the secret value is empty")]
    EmptySecret,

    #[error("secret {name} was not stored in environment {environment}")]
    SecretNotStored { name: String, environment: String },

    #[error("SECRET LEFT BEHIND: secret {name} is still in environment {environment}; delete it by hand")]
    SecretLeftBehind { name: String, environment: String },

    #[error("no new run of workflow {workflow} appeared within {seconds} s of the dispatch")]
    RunNotFound { workflow: String, seconds: u64 },

    #[error("run {url} did not finish within {minutes} min")]
    RunTimedOut { url: String, minutes: u64 },

    #[error("run {url} ended with {conclusion}")]
    RunFailed {
        url: String,
        conclusion: RunConclusion,
    },

    #[error("interrupted")]
    Interrupted,
}
