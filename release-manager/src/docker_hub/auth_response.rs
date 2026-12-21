use serde::Deserialize;

/// The answer to `POST /v2/auth/token`.
#[derive(Deserialize)]
pub(super) struct AuthResponse {
    pub access_token: String,
}
