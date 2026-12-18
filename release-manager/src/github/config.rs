//! Environment variables and defaults of the GitHub API client.

/// Token for the GitHub API, read first. The `gh` CLI reads the same name.
pub const GH_TOKEN_ENV: &str = "GH_TOKEN";

/// Token for the GitHub API, read when `GH_TOKEN` is not set. GitHub Actions
/// sets it.
pub const GITHUB_TOKEN_ENV: &str = "GITHUB_TOKEN";

/// Base URL of the API, overridable for GitHub Enterprise and for tests.
pub const GITHUB_API_URL_ENV: &str = "GITHUB_API_URL";

/// The public GitHub API.
pub const DEFAULT_API_URL: &str = "https://api.github.com";

/// REST API version this client is written against.
pub const API_VERSION: &str = "2022-11-28";

/// User agent of every request; GitHub rejects requests without one.
pub const USER_AGENT: &str = concat!("release-manager/", env!("CARGO_PKG_VERSION"));
