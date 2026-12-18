use serde::Deserialize;

/// The JSON body GitHub sends with an error status.
#[derive(Debug, Deserialize)]
pub(super) struct ApiErrorBody {
    pub message: String,
}
