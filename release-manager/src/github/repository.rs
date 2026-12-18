use std::fmt;
use std::str::FromStr;

use super::GithubError;

/// A GitHub repository, written `owner/name`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repository {
    pub owner: String,
    pub name: String,
}

impl Repository {
    /// GitHub allows letters, digits, `-`, `_` and `.` in owner and
    /// repository names; anything else would change the API path.
    fn is_valid_part(part: &str) -> bool {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    }
}

impl FromStr for Repository {
    type Err = GithubError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.split_once('/') {
            Some((owner, name)) if Self::is_valid_part(owner) && Self::is_valid_part(name) => {
                Ok(Self {
                    owner: owner.to_string(),
                    name: name.to_string(),
                })
            }
            _ => Err(GithubError::InvalidRepository(s.to_string())),
        }
    }
}

impl fmt::Display for Repository {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.owner, self.name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_owner_and_name() {
        let repo: Repository = "o1-labs/mina-lightnet-docker".parse().unwrap();
        assert_eq!(repo.owner, "o1-labs");
        assert_eq!(repo.name, "mina-lightnet-docker");
        assert_eq!(repo.to_string(), "o1-labs/mina-lightnet-docker");
    }

    #[test]
    fn rejects_anything_but_owner_slash_name() {
        for bad in [
            "", "o1-labs", "/x", "x/", "a/b/c", "a/b c", "a/../b", "a/b?x",
        ] {
            assert!(bad.parse::<Repository>().is_err(), "{bad:?} was accepted");
        }
    }
}
