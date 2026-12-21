use serde::Deserialize;

/// A personal access token as Docker Hub lists it; the value itself is
/// redacted by Docker Hub and not kept here.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct AccessToken {
    pub uuid: String,
    pub token_label: String,
    pub is_active: bool,
}
