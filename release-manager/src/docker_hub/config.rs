//! Environment variables and defaults of the Docker Hub API client.

/// Base URL of the API, overridable for tests.
pub const DOCKER_HUB_API_URL_ENV: &str = "DOCKER_HUB_API_URL";

/// The public Docker Hub API.
pub const DEFAULT_API_URL: &str = "https://hub.docker.com";

/// Where a user switches off or deletes their personal access tokens.
pub const ACCESS_TOKENS_PAGE: &str = "https://app.docker.com/settings/personal-access-tokens";
