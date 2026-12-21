use std::fmt;

use serde::Serialize;

/// The body of `POST /v2/auth/token`.
#[derive(Serialize)]
pub(super) struct AuthRequest<'a> {
    /// The username, for a personal access token.
    pub identifier: &'a str,
    pub secret: &'a str,
}

impl fmt::Debug for AuthRequest<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AuthRequest")
            .field("identifier", &self.identifier)
            .field("secret", &"<redacted>")
            .finish()
    }
}
