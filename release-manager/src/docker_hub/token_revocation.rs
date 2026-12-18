use super::{DockerHubClient, DockerHubError};

/// Switches off one personal access token after a release: found by its
/// label before the release, switched off and checked after it.
pub struct TokenRevocation {
    client: DockerHubClient,
    username: String,
    label: String,
    uuid: String,
}

impl TokenRevocation {
    /// Logs in with `secret` and finds the one active token labelled
    /// `label`. Fails before the release when the token, the username or the
    /// label is wrong, or when Docker Hub does not let the token list tokens.
    pub async fn prepare(
        client: DockerHubClient,
        username: &str,
        label: &str,
        secret: &str,
    ) -> Result<Self, DockerHubError> {
        let session = client.login(username, secret).await?;
        let matching: Vec<_> = client
            .access_tokens(&session)
            .await?
            .into_iter()
            .filter(|token| token.is_active && token.token_label == label)
            .collect();
        let uuid = match matching.as_slice() {
            [token] => token.uuid.clone(),
            [] => {
                return Err(DockerHubError::TokenNotFound {
                    label: label.to_string(),
                })
            }
            _ => {
                return Err(DockerHubError::AmbiguousLabel {
                    label: label.to_string(),
                    count: matching.len(),
                })
            }
        };
        Ok(Self {
            client,
            username: username.to_string(),
            label: label.to_string(),
            uuid,
        })
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    /// Switches the token off, then checks that `secret` no longer logs in.
    /// If it still does, the label named another token: that one is switched
    /// back on and the mistake reported.
    pub async fn revoke(&self, secret: &str) -> Result<(), DockerHubError> {
        let session = self.client.login(&self.username, secret).await?;
        self.client.set_active(&session, &self.uuid, false).await?;

        match self.client.login(&self.username, secret).await {
            Err(error) if error.is_refused_credential() => Ok(()),
            Err(error) => Err(DockerHubError::Unconfirmed {
                label: self.label.clone(),
                source: Box::new(error),
            }),
            Ok(_) => {
                let reactivated = self
                    .client
                    .set_active(&session, &self.uuid, true)
                    .await
                    .is_ok();
                Err(DockerHubError::LabelNamesAnotherToken {
                    label: self.label.clone(),
                    reactivated,
                })
            }
        }
    }
}

#[cfg(test)]
mod tests;
