//! Helpers d'accès BDD partagés (T-012) : pagination, tri.
//!
//! Utilisés par les listes paginées (organisations, projets, templates,
//! exécutions…) à partir du Sprint 3.

use serde::{Deserialize, Serialize};

pub const DEFAULT_PER_PAGE: u32 = 20;
pub const MAX_PER_PAGE: u32 = 100;

/// Paramètres de pagination extraits de la query string (`?page=2&per_page=50`).
///
/// Désérialisation tolérante : quand `PageParams` est utilisé via
/// `#[serde(flatten)]`, serde_urlencoded bufferise les valeurs en chaînes —
/// il faut donc accepter `"100"` comme `100`.
#[derive(Debug, Clone, Deserialize)]
pub struct PageParams {
    #[serde(default = "default_page", deserialize_with = "u32_forgiving")]
    pub page: u32,
    #[serde(default = "default_per_page", deserialize_with = "u32_forgiving")]
    pub per_page: u32,
}

fn u32_forgiving<'de, D>(deserializer: D) -> Result<u32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    struct Forgiving;
    impl serde::de::Visitor<'_> for Forgiving {
        type Value = u32;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("un entier (ou une chaîne d'entier)")
        }
        fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<u32, E> {
            u32::try_from(v).map_err(E::custom)
        }
        fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<u32, E> {
            u32::try_from(v).map_err(E::custom)
        }
        fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<u32, E> {
            v.parse().map_err(E::custom)
        }
    }
    deserializer.deserialize_any(Forgiving)
}

fn default_page() -> u32 {
    1
}

fn default_per_page() -> u32 {
    DEFAULT_PER_PAGE
}

impl Default for PageParams {
    fn default() -> Self {
        Self {
            page: 1,
            per_page: DEFAULT_PER_PAGE,
        }
    }
}

impl PageParams {
    /// Borne les valeurs (page ≥ 1, per_page ∈ [1, MAX_PER_PAGE]).
    pub fn clamped(&self) -> Self {
        Self {
            page: self.page.max(1),
            per_page: self.per_page.clamp(1, MAX_PER_PAGE),
        }
    }

    pub fn limit(&self) -> i64 {
        i64::from(self.clamped().per_page)
    }

    pub fn offset(&self) -> i64 {
        let p = self.clamped();
        i64::from(p.page - 1) * i64::from(p.per_page)
    }
}

/// Page de résultats avec le total (pour la pagination côté frontend).
#[derive(Debug, Serialize)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub total: i64,
    pub page: u32,
    pub per_page: u32,
}

impl<T> Page<T> {
    pub fn new(items: Vec<T>, total: i64, params: &PageParams) -> Self {
        let p = params.clamped();
        Self {
            items,
            total,
            page: p.page,
            per_page: p.per_page,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets() {
        let p = PageParams {
            page: 1,
            per_page: 20,
        };
        assert_eq!((p.limit(), p.offset()), (20, 0));
        let p = PageParams {
            page: 3,
            per_page: 50,
        };
        assert_eq!((p.limit(), p.offset()), (50, 100));
    }

    #[test]
    fn clamping() {
        let p = PageParams {
            page: 0,
            per_page: 10_000,
        };
        assert_eq!((p.limit(), p.offset()), (i64::from(MAX_PER_PAGE), 0));
    }
}
