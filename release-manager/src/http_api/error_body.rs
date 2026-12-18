use serde::Deserialize;

/// The JSON body an API sends with an error status. GitHub puts the text in
/// `message`; Docker Hub uses `message` or `detail`.
#[derive(Debug, Deserialize)]
pub(super) struct ErrorBody {
    message: Option<String>,
    detail: Option<String>,
}

impl ErrorBody {
    pub(super) fn into_text(self) -> Option<String> {
        self.message.or(self.detail)
    }
}
