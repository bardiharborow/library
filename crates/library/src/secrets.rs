//! Keeps tokens unreadable in the database, and makes ones that can't be guessed.

use aes_gcm::{
    Aes256Gcm, Key,
    aead::{Aead, KeyInit, Nonce},
};
use anyhow::anyhow;
use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD};
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

const NONCE: usize = 12;

/// Encrypts something. The result can only be read with the same key.
pub fn seal(key: &[u8; 32], plain: &[u8]) -> anyhow::Result<Vec<u8>> {
    let random: [u8; NONCE] = rand::random();
    let nonce = Nonce::<Aes256Gcm>::from(random);
    let sealed = Aes256Gcm::new(&Key::<Aes256Gcm>::from(*key))
        .encrypt(&nonce, plain)
        .map_err(|_error| anyhow!("failed to encrypt"))?;
    Ok([random.as_slice(), &sealed].concat())
}

pub fn open(key: &[u8; 32], sealed: &[u8]) -> anyhow::Result<Vec<u8>> {
    let (nonce, sealed) = sealed
        .split_first_chunk::<NONCE>()
        .ok_or_else(|| anyhow!("encrypted data is too short"))?;
    Aes256Gcm::new(&Key::<Aes256Gcm>::from(*key))
        .decrypt(&Nonce::<Aes256Gcm>::from(*nonce), sealed)
        .map_err(|_error| anyhow!("failed to decrypt, so SECRET_KEY may have changed"))
}

/// Proves that a value comes from this app, for one `purpose`.
pub fn sign(key: &[u8; 32], purpose: &str, value: &str) -> String {
    BASE64_URL_SAFE_NO_PAD.encode(mac(key, purpose, value).finalize().into_bytes())
}

pub fn verify(key: &[u8; 32], purpose: &str, value: &str, signature: &str) -> bool {
    BASE64_URL_SAFE_NO_PAD
        .decode(signature)
        .is_ok_and(|signature| mac(key, purpose, value).verify_slice(&signature).is_ok())
}

fn mac(key: &[u8; 32], purpose: &str, value: &str) -> Hmac<Sha256> {
    #[expect(clippy::expect_used, reason = "HMAC takes keys of any length")]
    let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(key).expect("any key works");
    mac.update(purpose.as_bytes());
    // Otherwise, text could move from one to the other.
    mac.update(&[0]);
    mac.update(value.as_bytes());
    mac
}

/// 256 random bits, which can't be guessed.
pub fn new_token() -> String {
    BASE64_URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>())
}

/// Enough for random tokens, unlike for passwords that people choose.
pub fn hash(token: &str) -> Vec<u8> {
    Sha256::digest(token).to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sealed_data_needs_its_key() {
        let sealed = seal(&[1; 32], b"token").unwrap();
        assert_eq!(open(&[1; 32], &sealed).unwrap(), b"token");
        assert_ne!(sealed, seal(&[1; 32], b"token").unwrap());
        assert!(open(&[2; 32], &sealed).is_err());
        assert!(open(&[1; 32], b"short").is_err());
    }

    #[test]
    fn signatures_are_for_one_purpose() {
        let signature = sign(&[1; 32], "csrf", "a");
        assert!(verify(&[1; 32], "csrf", "a", &signature));
        assert!(!verify(&[1; 32], "csrf", "b", &signature));
        assert!(!verify(&[1; 32], "cursor", "a", &signature));
        assert!(!verify(&[1; 32], "csrf", "a", "?"));
    }
}
