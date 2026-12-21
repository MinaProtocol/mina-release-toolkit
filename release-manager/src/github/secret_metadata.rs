use chrono::{DateTime, Utc};
use serde::Deserialize;

/// What GitHub tells about a stored secret. The value itself is never
/// readable through the API.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SecretMetadata {
    pub name: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl SecretMetadata {
    /// Whether this is a fresh write compared with what was there `before`.
    ///
    /// Compares GitHub's own timestamps with each other, never with the local
    /// clock, so clock skew cannot make an old value look new.
    pub fn is_newer_than(&self, before: Option<&SecretMetadata>) -> bool {
        before.is_none_or(|before| self.updated_at > before.updated_at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(updated_at: &str) -> SecretMetadata {
        SecretMetadata {
            name: "DOCKER_HUB_PASSWORD".to_string(),
            created_at: "2026-01-01T00:00:00Z".parse().unwrap(),
            updated_at: updated_at.parse().unwrap(),
        }
    }

    #[test]
    fn a_secret_that_did_not_exist_is_new() {
        assert!(at("2026-12-18T10:00:00Z").is_newer_than(None));
    }

    #[test]
    fn a_later_update_is_new_and_the_same_one_is_not() {
        let before = at("2026-12-18T10:00:00Z");
        assert!(at("2026-12-18T10:00:01Z").is_newer_than(Some(&before)));
        assert!(!at("2026-12-18T10:00:00Z").is_newer_than(Some(&before)));
    }
}
