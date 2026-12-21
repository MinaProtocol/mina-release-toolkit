use serde::Deserialize;

use super::AccessToken;

/// A page of `GET /v2/access-tokens`.
#[derive(Debug, Deserialize)]
pub(super) struct AccessTokenPage {
    pub results: Vec<AccessToken>,
    pub next: Option<String>,
}
