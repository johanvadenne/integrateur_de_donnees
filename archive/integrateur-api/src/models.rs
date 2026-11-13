use chrono::{DateTime, Utc};
use serde::Serialize;
use uuid::Uuid;

/// Ligne de la table `users` (T-019). Ne jamais sérialiser tel quel :
/// exposer [`UserPublic`] à la place.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct User {
    pub id: Uuid,
    pub email: String,
    pub password_hash: Option<String>,
    pub display_name: String,
    pub avatar_url: Option<String>,
    pub locale: String,
    pub theme: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Représentation publique d'un utilisateur (sans hash).
#[derive(Debug, Serialize)]
pub struct UserPublic {
    pub id: Uuid,
    pub email: String,
    pub display_name: String,
    pub avatar_url: Option<String>,
    pub locale: String,
    pub theme: String,
    pub created_at: DateTime<Utc>,
}

impl From<User> for UserPublic {
    fn from(u: User) -> Self {
        Self {
            id: u.id,
            email: u.email,
            display_name: u.display_name,
            avatar_url: u.avatar_url,
            locale: u.locale,
            theme: u.theme,
            created_at: u.created_at,
        }
    }
}

/// Session active telle qu'exposée à l'utilisateur (T-023).
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct SessionInfo {
    pub id: Uuid,
    pub ip: Option<String>,
    pub user_agent: Option<String>,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

// ---------------------------------------------------------------------------
// Entités métier (Sprint 3)
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Organization {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
    pub owner_id: Uuid,
    /// Logo personnalisé (data URL, plafonné côté API) — retour test.
    pub logo: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Organisation avec le rôle de l'utilisateur courant (listes).
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct OrganizationWithRole {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
    pub owner_id: Uuid,
    pub logo: Option<String>,
    pub role: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Membre d'une organisation ou d'un workspace.
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Member {
    pub user_id: Uuid,
    pub email: String,
    pub display_name: String,
    pub role: String,
    pub joined_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Workspace {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
    pub organization_id: Uuid,
    /// Couleur d'identification (#rrggbb) — retour test.
    pub color: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Project {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub workspace_id: Uuid,
    pub tags: serde_json::Value,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Connexion telle qu'exposée par l'API : jamais les credentials (T-025).
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct ConnectionInfo {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub connector_type: String,
    pub config: serde_json::Value,
    pub capabilities: String,
    pub has_credentials: bool,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// Pipelines du workspace qui référencent cette connexion (liste enrichie).
    #[sqlx(default)]
    #[serde(default)]
    pub used_by_pipelines: i64,
    #[sqlx(default)]
    pub last_tested_at: Option<DateTime<Utc>>,
    #[sqlx(default)]
    pub last_test_ok: Option<bool>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Template {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub project_id: Uuid,
    pub owner_id: Option<Uuid>,
    pub current_version: i32,
    pub tags: serde_json::Value,
    /// Publié sur l'API (webhook actif) — colonne calculée par list/get,
    /// false par défaut sur les autres requêtes (retour test).
    #[sqlx(default)]
    #[serde(default)]
    pub published: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Métadonnées d'une version (liste de l'historique, sans le contenu).
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct TemplateVersionMeta {
    pub id: Uuid,
    pub template_id: Uuid,
    pub version_number: i32,
    pub schema_version: String,
    pub commit_message: Option<String>,
    pub author_id: Option<Uuid>,
    /// Nom affiché de l'auteur (JOIN users) — onglet Information (retour test 04).
    #[sqlx(default)]
    #[serde(default)]
    pub author_name: Option<String>,
    pub hash_sha256: String,
    pub created_at: DateTime<Utc>,
}

/// Plugin WASM installé dans un workspace (T-069).
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Plugin {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub version: String,
    pub plugin_type: String,
    pub interface: String,
    pub manifest: serde_json::Value,
    pub installed_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

/// Trigger de pipeline (T-078). `secret_hash` n'est jamais exposé.
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Trigger {
    pub id: Uuid,
    pub template_id: Uuid,
    pub trigger_type: String,
    pub enabled: bool,
    pub config: serde_json::Value,
    pub webhook_path: Option<String>,
    pub next_run_at: Option<DateTime<Utc>>,
    pub watermark: Option<DateTime<Utc>>,
    pub last_fired_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

/// Exécution d'un pipeline (T-098).
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Execution {
    pub id: Uuid,
    pub template_id: Uuid,
    pub version_number: Option<i32>,
    pub user_id: Option<Uuid>,
    pub trigger_type: String,
    pub mode: String,
    pub status: String,
    pub started_at: Option<DateTime<Utc>>,
    pub finished_at: Option<DateTime<Utc>>,
    pub duration_ms: Option<i64>,
    pub rows_processed: Option<i64>,
    pub bytes_processed: Option<i64>,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
}

/// Version complète, contenu inclus.
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct TemplateVersion {
    pub id: Uuid,
    pub template_id: Uuid,
    pub version_number: i32,
    pub schema_version: String,
    pub content: serde_json::Value,
    pub commit_message: Option<String>,
    pub author_id: Option<Uuid>,
    pub hash_sha256: String,
    pub created_at: DateTime<Utc>,
}
