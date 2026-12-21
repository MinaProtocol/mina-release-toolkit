use serde::Deserialize;

/// The credential of a profile is a Docker Hub user and personal access token.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DockerHubProfile {
    /// Secret the workflow reads the Docker Hub user from.
    pub user_secret: String,
    /// Secret the workflow reads the access token from.
    pub token_secret: String,
    /// Label the access token has in Docker Hub; the token is found by it and
    /// switched off when the release ends.
    pub token_label: String,
}
