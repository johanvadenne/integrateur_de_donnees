//! Chiffrement des secrets de connexions (FT-03) : AES-256-GCM.
//! Format stocké : `nonce (12 octets) ∥ ciphertext+tag`.
//! Clé : `ENCRYPTION_KEY` (64 hex = 32 octets). Fail-fast hors ALLOW_INSECURE_DEFAULTS (FT-09).

use aes_gcm::aead::{Aead, KeyInit, OsRng};
use aes_gcm::{AeadCore, Aes256Gcm, Nonce};

use crate::boot_secrets;
use crate::error::AppError;

const NONCE_LEN: usize = 12;
const DEV_KEY: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";

pub fn resolve_encryption_key() -> String {
    boot_secrets::resolve_encryption_key_hex()
}

pub fn cipher(encryption_key: &str) -> Result<Aes256Gcm, AppError> {
    let bytes = decode_hex(encryption_key)
        .filter(|b| b.len() == 32)
        .ok_or_else(|| {
            AppError::BadRequest(
                "ENCRYPTION_KEY invalide : attendu 64 caractères hexadécimaux".into(),
            )
        })?;
    Aes256Gcm::new_from_slice(&bytes).map_err(|_| AppError::Internal)
}

pub fn encrypt(cipher: &Aes256Gcm, plaintext: &[u8]) -> Result<Vec<u8>, AppError> {
    let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
    let ciphertext = cipher
        .encrypt(&nonce, plaintext)
        .map_err(|_| AppError::Internal)?;
    let mut out = nonce.to_vec();
    out.extend(ciphertext);
    Ok(out)
}

pub fn decrypt(cipher: &Aes256Gcm, data: &[u8]) -> Result<Vec<u8>, AppError> {
    if data.len() <= NONCE_LEN {
        return Err(AppError::Internal);
    }
    let (nonce, ciphertext) = data.split_at(NONCE_LEN);
    cipher
        .decrypt(Nonce::from_slice(nonce), ciphertext)
        .map_err(|_| AppError::Internal)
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

    #[test]
    fn round_trip() {
        let c = cipher(DEV_KEY).unwrap();
        let secret = br#"{"password":"tr3s-secret"}"#;
        let encrypted = encrypt(&c, secret).unwrap();
        assert_eq!(decrypt(&c, &encrypted).unwrap(), secret);
    }
}
