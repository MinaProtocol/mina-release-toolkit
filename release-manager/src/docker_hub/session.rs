use std::fmt;

use zeroize::Zeroizing;

/// A logged-in Docker Hub API session: a bearer token that expires after ten
/// minutes. Never shown by `Debug`.
pub struct Session(Zeroizing<String>);

impl Session {
    pub fn new(bearer: String) -> Self {
        Self(Zeroizing::new(bearer))
    }

    pub fn bearer(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Session(<redacted>)")
    }
}
