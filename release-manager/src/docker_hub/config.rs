//! Environment variables and defaults of the Docker Hub API client.

/// Base URL of the API, overridable for tests.
pub const DOCKER_HUB_API_URL_ENV: &str = "DOCKER_HUB_API_URL";

/// The public Docker Hub API.
pub const DEFAULT_API_URL: &str = "https://hub.docker.com";

/// Tokens read per page when looking a token up by label.
pub const PAGE_SIZE: u32 = 100;

/// Pages read at most; an account with more tokens than this is unexpected.
pub const MAX_PAGES: u32 = 20;
