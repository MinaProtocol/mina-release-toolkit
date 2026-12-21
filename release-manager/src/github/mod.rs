//! A small client for the parts of the GitHub REST API that a release needs:
//! environment secrets, workflow runs and one file of the repository.
//!
//! It talks to the API directly and encrypts secret values itself, the way
//! GitHub requires (a libsodium sealed box to the environment's public key).
//! The `gh` CLI is used only to borrow its login token when no token variable
//! is set.

mod client;
pub mod config;
mod error;
mod public_key;
mod repository;
mod run_conclusion;
mod run_status;
mod sealed_secret;
mod secret_metadata;
mod workflow_dispatch;
mod workflow_input;
mod workflow_run;
mod workflow_run_list;

pub use client::GithubClient;
pub use error::GithubError;
pub use public_key::EnvironmentPublicKey;
pub use repository::Repository;
pub use run_conclusion::RunConclusion;
pub use run_status::RunStatus;
pub use sealed_secret::SealedSecret;
pub use secret_metadata::SecretMetadata;
pub use workflow_dispatch::WorkflowDispatch;
pub use workflow_input::WorkflowInput;
pub use workflow_run::WorkflowRun;
pub use workflow_run_list::WorkflowRunList;
