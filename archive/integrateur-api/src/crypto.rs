//! Chiffrement des secrets de connexions (T-024) : AES-256-GCM.
//!
//! Format stocké : `nonce (12 octets) ∥ ciphertext+tag`. La clé vient de
//! `ENCRYPTION_KEY` (64 caractères hexadécimaux = 32 octets).

use aes_gcm::aead::{Aead, KeyInit, OsRng};
use aes_gcm::{AeadCore, Aes256Gcm, Nonce};

use crate::errors::AppError;

const NONCE_LEN: usize = 12;

/// Construit le chiffreur depuis la clé hex de la config.
pub fn cipher(encryption_key: Option<&str>) -> Result<Aes256Gcm, AppError> {
    let hex = encryption_key.ok_or_else(|| {
        AppError::Internal(anyhow::anyhow!(
            "ENCRYPTION_KEY non configurée : impossible de chiffrer les secrets"
        ))
    })?;
    let bytes = decode_hex(hex).filter(|b| b.len() == 32).ok_or_else(|| {
        AppError::Internal(anyhow::anyhow!(
            "ENCRYPTION_KEY invalide : attendu 64 caractères hexadécimaux"
        ))
    })?;
    Aes256Gcm::new_from_slice(&bytes)
        .map_err(|e| AppError::Internal(anyhow::anyhow!("clé AES invalide : {e}")))
}

pub fn encrypt(cipher: &Aes256Gcm, plaintext: &[u8]) -> Result<Vec<u8>, AppError> {
    let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
    let ciphertext = cipher
        .encrypt(&nonce, plaintext)
        .map_err(|e| AppError::Internal(anyhow::anyhow!("chiffrement : {e}")))?;
    let mut out = nonce.to_vec();
    out.extend(ciphertext);
    Ok(out)
}

pub fn decrypt(cipher: &Aes256Gcm, data: &[u8]) -> Result<Vec<u8>, AppError> {
    if data.len() <= NONCE_LEN {
        return Err(AppError::Internal(anyhow::anyhow!(
            "données chiffrées tronquées"
        )));
    }
    let (nonce, ciphertext) = data.split_at(NONCE_LEN);
    cipher
        .decrypt(Nonce::from_slice(nonce), ciphertext)
        .map_err(|e| AppError::Internal(anyhow::anyhow!("déchiffrement : {e}")))
}

fn decode_hex(hex: &str) -> Option<Vec<u8>> {
    if !hex.len().is_multiple_of(2) {
        return None;
    }
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";

    #[test]
    fn round_trip() {
        let c = cipher(Some(KEY)).unwrap();
        let secret = br#"{"password":"tr3s-secret"}"#;
        let encrypted = encrypt(&c, secret).unwrap();
        assert_ne!(&encrypted[NONCE_LEN..], secret.as_slice());
        assert_eq!(decrypt(&c, &encrypted).unwrap(), secret);
    }

    #[test]
    fn nonces_differ() {
        let c = cipher(Some(KEY)).unwrap();
        assert_ne!(encrypt(&c, b"x").unwrap(), encrypt(&c, b"x").unwrap());
    }

    #[test]
    fn bad_key_rejected() {
        assert!(cipher(None).is_err());
        assert!(cipher(Some("zz")).is_err());
        assert!(cipher(Some("abcd")).is_err()); // trop courte
    }

    #[test]
    fn tampering_detected() {
        let c = cipher(Some(KEY)).unwrap();
        let mut encrypted = encrypt(&c, b"secret").unwrap();
        let last = encrypted.len() - 1;
        encrypted[last] ^= 0xff;
        assert!(decrypt(&c, &encrypted).is_err());
    }
}
