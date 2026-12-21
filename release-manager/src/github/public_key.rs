use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use crypto_box::aead::OsRng;
use crypto_box::PublicKey;
use serde::Deserialize;

use super::{GithubError, SealedSecret};

/// The public key of an environment, which secret values are encrypted to.
/// Only GitHub holds the matching private key.
#[derive(Debug, Clone, Deserialize)]
pub struct EnvironmentPublicKey {
    pub key_id: String,
    /// Base64 of the 32-byte X25519 public key.
    pub key: String,
}

impl EnvironmentPublicKey {
    /// Encrypts `plaintext` as a libsodium sealed box (`crypto_box_seal`),
    /// the format GitHub's secrets API expects.
    pub fn seal(&self, plaintext: &[u8]) -> Result<SealedSecret, GithubError> {
        let invalid = || GithubError::InvalidPublicKey {
            key_id: self.key_id.clone(),
        };
        let bytes: [u8; crypto_box::KEY_SIZE] = BASE64
            .decode(&self.key)
            .map_err(|_| invalid())?
            .try_into()
            .map_err(|_| invalid())?;
        let ciphertext = PublicKey::from(bytes)
            .seal(&mut OsRng, plaintext)
            .map_err(|_| GithubError::Seal)?;
        Ok(SealedSecret {
            encrypted_value: BASE64.encode(ciphertext),
            key_id: self.key_id.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crypto_box::SecretKey;

    fn key_pair() -> (SecretKey, EnvironmentPublicKey) {
        let secret = SecretKey::generate(&mut OsRng);
        let public = EnvironmentPublicKey {
            key_id: "568250167242549743".to_string(),
            key: BASE64.encode(secret.public_key().as_bytes()),
        };
        (secret, public)
    }

    #[test]
    fn sealed_value_opens_with_the_private_key() {
        let (secret, public) = key_pair();
        let sealed = public.seal(b"dckr_pat_example").unwrap();
        assert_eq!(sealed.key_id, "568250167242549743");
        let ciphertext = BASE64.decode(sealed.encrypted_value).unwrap();
        assert_eq!(secret.unseal(&ciphertext).unwrap(), b"dckr_pat_example");
    }

    #[test]
    fn each_seal_uses_a_new_ephemeral_key() {
        let (_, public) = key_pair();
        let a = public.seal(b"same").unwrap();
        let b = public.seal(b"same").unwrap();
        assert_ne!(a.encrypted_value, b.encrypted_value);
    }

    #[test]
    fn rejects_a_key_of_the_wrong_length() {
        let public = EnvironmentPublicKey {
            key_id: "1".to_string(),
            key: BASE64.encode([0u8; 31]),
        };
        assert!(matches!(
            public.seal(b"x"),
            Err(GithubError::InvalidPublicKey { .. })
        ));
    }
}
