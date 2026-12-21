use std::fmt;

use zeroize::Zeroizing;

use super::ReleaseWindowError;

/// A secret value held in memory only, wiped when dropped, and never shown by
/// `Debug`.
pub struct SecretValue(Zeroizing<String>);

impl SecretValue {
    /// Takes `value` without its line ending; an empty value is an error.
    pub fn new(value: String) -> Result<Self, ReleaseWindowError> {
        let mut value = Zeroizing::new(value);
        let trimmed_len = value.trim_end_matches(['\r', '\n']).len();
        value.truncate(trimmed_len);
        if value.is_empty() {
            return Err(ReleaseWindowError::EmptySecret);
        }
        Ok(Self(value))
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SecretValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretValue(<redacted>)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_the_line_ending() {
        let value = SecretValue::new("dckr_pat_x\r\n".to_string()).unwrap();
        assert_eq!(value.expose(), "dckr_pat_x");
    }

    #[test]
    fn rejects_an_empty_value() {
        assert!(matches!(
            SecretValue::new("\n".to_string()),
            Err(ReleaseWindowError::EmptySecret)
        ));
    }

    #[test]
    fn debug_does_not_show_the_value() {
        let value = SecretValue::new("dckr_pat_x".to_string()).unwrap();
        assert!(!format!("{value:?}").contains("dckr_pat_x"));
    }
}
