//! Hachage argon2 et politique de mot de passe fort (T-020).

use argon2::password_hash::{rand_core::OsRng, PasswordHash, SaltString};
use argon2::{Argon2, PasswordHasher, PasswordVerifier};

use crate::errors::AppError;

pub fn hash(password: &str) -> Result<String, AppError> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| AppError::Internal(anyhow::anyhow!("hachage argon2 : {e}")))
}

pub fn verify(password: &str, stored_hash: &str) -> bool {
    PasswordHash::new(stored_hash)
        .map(|parsed| {
            Argon2::default()
                .verify_password(password.as_bytes(), &parsed)
                .is_ok()
        })
        .unwrap_or(false)
}

/// Politique minimale : 10 caractères, au moins une lettre et un chiffre.
/// À durcir plus tard (dictionnaire, zxcvbn…).
pub fn validate_strength(password: &str) -> Result<(), AppError> {
    let long_enough = password.chars().count() >= 10;
    let has_letter = password.chars().any(|c| c.is_alphabetic());
    let has_digit = password.chars().any(|c| c.is_ascii_digit());
    if long_enough && has_letter && has_digit {
        Ok(())
    } else {
        Err(AppError::BadRequest(
            "mot de passe trop faible : 10 caractères minimum, avec au moins une lettre et un chiffre".into(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_then_verify() {
        let h = hash("correct horse 42").unwrap();
        assert!(verify("correct horse 42", &h));
        assert!(!verify("mauvais mot de passe 1", &h));
    }

    #[test]
    fn strength_policy() {
        assert!(validate_strength("abcdefgh12").is_ok());
        assert!(validate_strength("court1").is_err()); // trop court
        assert!(validate_strength("aaaaaaaaaaaa").is_err()); // pas de chiffre
        assert!(validate_strength("123456789012").is_err()); // pas de lettre
    }
}
