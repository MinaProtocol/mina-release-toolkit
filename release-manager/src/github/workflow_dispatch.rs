use std::collections::BTreeMap;

use serde::Serialize;

use super::WorkflowInput;

/// The body of `POST .../actions/workflows/{workflow}/dispatches`.
#[derive(Debug, Clone, Default, Serialize)]
pub struct WorkflowDispatch {
    /// Branch or tag the run starts from.
    #[serde(rename = "ref")]
    pub git_ref: String,
    pub inputs: BTreeMap<String, String>,
}

impl WorkflowDispatch {
    pub fn new(git_ref: impl Into<String>, inputs: &[WorkflowInput]) -> Self {
        Self {
            git_ref: git_ref.into(),
            inputs: inputs
                .iter()
                .map(|input| (input.key.clone(), input.value.clone()))
                .collect(),
        }
    }
}
