use std::fmt;

use serde::Deserialize;

/// Where a workflow run is in its life.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunStatus {
    Requested,
    Queued,
    Pending,
    Waiting,
    InProgress,
    Completed,
    /// A status this client does not know yet; treated as still running.
    #[serde(other)]
    Other,
}

impl fmt::Display for RunStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::Requested => "requested",
            Self::Queued => "queued",
            Self::Pending => "pending",
            Self::Waiting => "waiting for approval",
            Self::InProgress => "in progress",
            Self::Completed => "completed",
            Self::Other => "unknown",
        };
        f.write_str(text)
    }
}
