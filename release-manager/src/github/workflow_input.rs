use std::str::FromStr;

use super::GithubError;

/// One `key=value` input of a workflow dispatch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkflowInput {
    pub key: String,
    pub value: String,
}

impl FromStr for WorkflowInput {
    type Err = GithubError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.split_once('=') {
            Some((key, value)) if !key.is_empty() => Ok(Self {
                key: key.to_string(),
                value: value.to_string(),
            }),
            _ => Err(GithubError::InvalidWorkflowInput(s.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_at_the_first_equals_sign() {
        let input: WorkflowInput = "tags=a=b".parse().unwrap();
        assert_eq!(input.key, "tags");
        assert_eq!(input.value, "a=b");
    }

    #[test]
    fn keeps_an_empty_value() {
        let input: WorkflowInput = "archs=".parse().unwrap();
        assert_eq!(input.value, "");
    }

    #[test]
    fn rejects_a_missing_key_or_equals_sign() {
        assert!("=x".parse::<WorkflowInput>().is_err());
        assert!("x".parse::<WorkflowInput>().is_err());
    }
}
