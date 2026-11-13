use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use sqlx::PgPool;
use uuid::Uuid;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub jwt_secret: String,
    pub encryption_key: String,
    /// Drapeaux d’annulation coopérative par exécution (FT-07).
    pub cancel_flags: Arc<Mutex<HashMap<Uuid, Arc<AtomicBool>>>>,
    /// `eval_id` WASM en cours par exécution (pour `cancel_eval` engine).
    pub active_evals: Arc<Mutex<HashMap<Uuid, String>>>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ResourceKind {
    Branch,
    Project,
    Folder,
    Connection,
}

impl ResourceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ResourceKind::Branch => "branch",
            ResourceKind::Project => "project",
            ResourceKind::Folder => "folder",
            ResourceKind::Connection => "connection",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "branch" => Some(Self::Branch),
            "project" => Some(Self::Project),
            "folder" => Some(Self::Folder),
            "connection" => Some(Self::Connection),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct UserRow {
    pub id: uuid::Uuid,
    pub email: String,
    pub password_hash: String,
    pub display_name: String,
}
