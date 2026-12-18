use serde::Serialize;

/// A secret value encrypted to an environment's public key: the body of
/// `PUT .../environments/{env}/secrets/{name}`.
#[derive(Debug, Clone, Serialize)]
pub struct SealedSecret {
    pub encrypted_value: String,
    pub key_id: String,
}
