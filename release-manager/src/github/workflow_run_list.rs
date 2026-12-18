use serde::Deserialize;

use super::WorkflowRun;

/// A page of `GET .../actions/workflows/{workflow}/runs`.
#[derive(Debug, Clone, Deserialize)]
pub struct WorkflowRunList {
    pub workflow_runs: Vec<WorkflowRun>,
}
