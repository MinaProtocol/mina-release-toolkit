use serde::Serialize;

/// The body of `PATCH /v2/access-tokens/{uuid}` that switches a token on or
/// off.
#[derive(Debug, Serialize)]
pub(super) struct TokenPatch {
    pub is_active: bool,
}
