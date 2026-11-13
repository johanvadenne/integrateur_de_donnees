//! Refresh tokens opaques (T-020) : 7 jours, stockés hachés (SHA-256),
//! rotation à chaque utilisation.

use sha2::{Digest, Sha256};
use uuid::Uuid;

pub const REFRESH_TOKEN_TTL_DAYS: i64 = 7;

/// Jeton opaque aléatoire (2 × UUID v4 ≈ 244 bits d'entropie).
pub fn generate() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

/// Seul le hash est stocké en base : un dump de la table ne permet pas
/// de rejouer les sessions.
pub fn hash(token: &str) -> String {
    let digest = Sha256::digest(token.as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_unique() {
        assert_ne!(generate(), generate());
    }

    #[test]
    fn hash_is_stable_and_hex() {
        let t = generate();
        assert_eq!(hash(&t), hash(&t));
        assert_eq!(hash(&t).len(), 64);
    }
}
