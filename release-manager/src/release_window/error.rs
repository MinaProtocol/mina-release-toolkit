use thiserror::Error;

use crate::github::{GithubError, RunConclusion};

/// Errors of a release window.
#[derive(Error, Debug)]
pub enum ReleaseWindowError {
    #[error(transparent)]
    Github(#[from] GithubError),

    #[error("repository {repo} has no {path}: add one, or pass --profile-file")]
    ProfileMissing { repo: String, path: String },

    #[error("could not read the profile file {path}: {source}")]
    ProfileRead {
        path: String,
        #[source]
        source: std::io::Error,
    },

    #[error("invalid release profile file: {0}")]
    ProfileInvalid(#[source] Box<toml::de::Error>),

    #[error("no release profile {profile:?}; the file has: {available}")]
    ProfileNotFound { profile: String, available: String },

    #[error(
        "release profile {profile:?} needs exactly one of `secret` and `[{profile}.docker_hub]`"
    )]
    ProfileCredential { profile: String },

    #[error("workflow input {key} needs a value")]
    InputRequired { key: String },

    #[error("could not read the answer: {0}")]
    ReadInput(#[source] std::io::Error),

    #[error("standard input ended before {prompt:?} was answered")]
    EndOfInput { prompt: String },

    #[error("could not read the secret value: {0}")]
    ReadSecret(#[source] std::io::Error),

    #[error("the secret value is empty")]
    EmptySecret,

    #[error("secret {name} was not stored in environment {environment}")]
    SecretNotStored { name: String, environment: String },

    #[error("SECRET LEFT BEHIND: {names} still in environment {environment}; delete by hand")]
    SecretLeftBehind { names: String, environment: String },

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
