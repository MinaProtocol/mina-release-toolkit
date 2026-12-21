use super::SecretValue;

/// One secret a release window stores, under the name the workflow reads.
#[derive(Debug)]
pub struct WindowSecret {
    pub name: String,
    pub value: SecretValue,
}
