use std::time::Duration;

/// How often and how long a release window waits on GitHub.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PollSettings {
    /// Pause between two status reads.
    pub interval: Duration,
    /// How long the dispatched run may take to appear in the run list.
    pub appear_timeout: Duration,
    /// How long the run may take to complete.
    pub run_timeout: Duration,
}

impl Default for PollSettings {
    fn default() -> Self {
        Self {
            interval: Duration::from_secs(15),
            appear_timeout: Duration::from_secs(120),
            run_timeout: Duration::from_secs(3 * 60 * 60),
        }
    }
}
