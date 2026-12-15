//! AES-256-GCM for the stored secrets (san-1078), on `ring`.
//!
//! The key comes from `SANSHAIN_SECRET_KEY` (or the file `SANSHAIN_SECRET_KEY_FILE`
//! names): 32 bytes, written as 64 hex characters or in base64. A sealed value is
//! the 12-byte nonce followed by the ciphertext and its tag.

use crate::domain::ports::SecretCipher;
use base64::Engine;
use ring::aead::{AES_256_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use ring::rand::{SecureRandom, SystemRandom};

pub struct AesGcmCipher {
    key: LessSafeKey,
    rng: SystemRandom,
}

impl AesGcmCipher {
    /// The cipher for a key as the operator wrote it. The error never repeats
    /// the key.
    pub fn from_key_text(text: &str) -> Result<Self, String> {
        let text = text.trim();
        let bytes = if text.len() == 64 && text.chars().all(|c| c.is_ascii_hexdigit()) {
            hex::decode(text).map_err(|_| "the secret key is not valid hex".to_string())?
        } else {
            base64::engine::general_purpose::STANDARD
                .decode(text)
                .map_err(|_| {
                    "the secret key must be 32 bytes, as 64 hex characters or in base64".to_string()
                })?
        };
        if bytes.len() != 32 {
            return Err(format!(
                "the secret key must be 32 bytes, as 64 hex characters or in base64; it has {}",
                bytes.len()
            ));
        }
        let key = UnboundKey::new(&AES_256_GCM, &bytes)
            .map_err(|_| "the secret key cannot be used for AES-256-GCM".to_string())?;
        Ok(Self {
            key: LessSafeKey::new(key),
            rng: SystemRandom::new(),
        })
    }
}

impl SecretCipher for AesGcmCipher {
    fn seal(&self, plain: &[u8]) -> Result<Vec<u8>, String> {
        let mut nonce = [0u8; NONCE_LEN];
        self.rng
            .fill(&mut nonce)
            .map_err(|_| "no random nonce available".to_string())?;
        let mut in_out = plain.to_vec();
        self.key
            .seal_in_place_append_tag(
                Nonce::assume_unique_for_key(nonce),
                Aad::empty(),
                &mut in_out,
            )
            .map_err(|_| "sealing failed".to_string())?;
        let mut sealed = nonce.to_vec();
        sealed.extend_from_slice(&in_out);
        Ok(sealed)
    }

    fn open(&self, sealed: &[u8]) -> Result<Vec<u8>, String> {
        let (nonce, body) = sealed
            .split_at_checked(NONCE_LEN)
            .ok_or_else(|| "the sealed value is too short".to_string())?;
        let nonce = Nonce::try_assume_unique_for_key(nonce)
            .map_err(|_| "the sealed value has no nonce".to_string())?;
        let mut in_out = body.to_vec();
        let plain = self
            .key
            .open_in_place(nonce, Aad::empty(), &mut in_out)
            .map_err(|_| "sealed with another key, or damaged".to_string())?;
        Ok(plain.to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEX_KEY: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";

    #[test]
    fn a_sealed_value_opens_with_its_key_only() {
        let cipher = AesGcmCipher::from_key_text(HEX_KEY).unwrap();
        let sealed = cipher.seal(b"bind-password").unwrap();
        assert_ne!(&sealed[NONCE_LEN..], b"bind-password");
        assert_eq!(cipher.open(&sealed).unwrap(), b"bind-password");
        // A fresh nonce each time.
        assert_ne!(cipher.seal(b"bind-password").unwrap(), sealed);
        let other = AesGcmCipher::from_key_text(&"ab".repeat(32)).unwrap();
        assert!(other.open(&sealed).is_err());
        assert!(cipher.open(b"short").is_err());
    }

    #[test]
    fn the_key_is_hex_or_base64_of_32_bytes_and_never_repeated() {
        let b64 = base64::engine::general_purpose::STANDARD.encode([7u8; 32]);
        assert!(AesGcmCipher::from_key_text(&format!(" {b64}\n")).is_ok());
        let short = AesGcmCipher::from_key_text("c2hvcnQ=").err().unwrap();
        assert!(
            short.contains("32 bytes") && !short.contains("c2hvcnQ"),
            "{short}"
        );
        assert!(AesGcmCipher::from_key_text("not a key!").is_err());
    }
}
