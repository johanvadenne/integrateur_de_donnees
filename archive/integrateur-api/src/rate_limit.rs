//! Limiteur de débit en mémoire (fenêtre glissante) — login / auth publics (S5).
//!
//! Appelé depuis `handlers/auth.rs` (login, register). Pas de dépendance externe.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Compteur par clé (IP, email…) : au plus `max` événements sur `window`.
pub struct RateLimiter {
    inner: Mutex<HashMap<String, Vec<Instant>>>,
    max: usize,
    window: Duration,
}

impl RateLimiter {
    pub fn new(max: usize, window_secs: u64) -> Self {
        Self {
            inner: Mutex::new(HashMap::new()),
            max,
            window: Duration::from_secs(window_secs),
        }
    }

    /// `true` si la tentative est acceptée ; `false` si le plafond est atteint.
    pub fn check(&self, key: &str) -> bool {
        let now = Instant::now();
        let mut map = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let entries = map.entry(key.to_string()).or_default();
        entries.retain(|t| now.duration_since(*t) < self.window);
        if entries.len() >= self.max {
            return false;
        }
        entries.push(now);
        if map.len() > 10_000 {
            map.retain(|_, v| !v.is_empty());
        }
        true
    }
}
