//! A small Docker Hub API client that checks a user and access token log in
//! before a release stores them.
//!
//! Docker Hub does not let a personal access token list or switch off access
//! tokens (`GET /v2/access-tokens` answers 403 "token issued from personal
//! access token is not allowed"); only a password login may. So the token is
//! switched off by hand after the release.

mod auth_request;
mod auth_response;
mod client;
pub mod config;
mod error;

pub use client::DockerHubClient;
pub use error::DockerHubError;
