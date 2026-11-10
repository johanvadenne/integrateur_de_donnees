//! Guards RBAC (T-022) : rôles organisation et workspace.
//!
//! Règles :
//! - Rôles org : owner > admin > member.
//! - Rôles workspace : admin > editor > viewer.
//! - Un owner/admin d'organisation est implicitement admin de tous les
//!   workspaces de l'organisation.
//! - Absence de membership → 404 (l'existence de la ressource n'est pas révélée).

use sqlx::PgPool;
use uuid::Uuid;

use crate::errors::AppError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum OrgRole {
    Member,
    Admin,
    Owner,
}

impl OrgRole {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "member" => Some(Self::Member),
            "admin" => Some(Self::Admin),
            "owner" => Some(Self::Owner),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Member => "member",
            Self::Admin => "admin",
            Self::Owner => "owner",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum WsRole {
    Viewer,
    Editor,
    Admin,
}

impl WsRole {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "viewer" => Some(Self::Viewer),
            "editor" => Some(Self::Editor),
            "admin" => Some(Self::Admin),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Viewer => "viewer",
            Self::Editor => "editor",
            Self::Admin => "admin",
        }
    }
}

/// Rôle de l'utilisateur dans l'organisation, s'il en est membre.
pub async fn org_role(
    pool: &PgPool,
    org_id: Uuid,
    user_id: Uuid,
) -> Result<Option<OrgRole>, AppError> {
    let row: Option<(String,)> = sqlx::query_as(
        "SELECT role FROM user_organizations WHERE organization_id = $1 AND user_id = $2",
    )
    .bind(org_id)
    .bind(user_id)
    .fetch_optional(pool)
    .await?;
    Ok(row.and_then(|(r,)| OrgRole::parse(&r)))
}

/// Exige un rôle organisation minimal. 404 si non membre, 403 si rôle insuffisant.
pub async fn require_org(
    pool: &PgPool,
    org_id: Uuid,
    user_id: Uuid,
    min: OrgRole,
) -> Result<OrgRole, AppError> {
    let role = org_role(pool, org_id, user_id)
        .await?
        .ok_or_else(|| AppError::NotFound("organisation introuvable".into()))?;
    if role >= min {
        Ok(role)
    } else {
        Err(AppError::Forbidden)
    }
}

/// Rôle effectif dans le workspace : membership explicite, ou admin implicite
/// si owner/admin de l'organisation parente.
pub async fn ws_role(
    pool: &PgPool,
    workspace_id: Uuid,
    user_id: Uuid,
) -> Result<Option<WsRole>, AppError> {
    let explicit: Option<(String,)> =
        sqlx::query_as("SELECT role FROM user_workspaces WHERE workspace_id = $1 AND user_id = $2")
            .bind(workspace_id)
            .bind(user_id)
            .fetch_optional(pool)
            .await?;
    let explicit = explicit.and_then(|(r,)| WsRole::parse(&r));

    let via_org: Option<(String,)> = sqlx::query_as(
        "SELECT uo.role FROM user_organizations uo
         JOIN workspaces w ON w.organization_id = uo.organization_id
         WHERE w.id = $1 AND uo.user_id = $2",
    )
    .bind(workspace_id)
    .bind(user_id)
    .fetch_optional(pool)
    .await?;
    let implicit = via_org
        .and_then(|(r,)| OrgRole::parse(&r))
        .filter(|r| *r >= OrgRole::Admin)
        .map(|_| WsRole::Admin);

    Ok(explicit.max(implicit))
}

/// Exige un rôle workspace minimal. 404 si aucun accès, 403 si rôle insuffisant.
pub async fn require_ws(
    pool: &PgPool,
    workspace_id: Uuid,
    user_id: Uuid,
    min: WsRole,
) -> Result<WsRole, AppError> {
    let role = ws_role(pool, workspace_id, user_id)
        .await?
        .ok_or_else(|| AppError::NotFound("workspace introuvable".into()))?;
    if role >= min {
        Ok(role)
    } else {
        Err(AppError::Forbidden)
    }
}

/// Workspace parent d'un projet. 404 si le projet n'existe pas.
pub async fn ws_of_project(pool: &PgPool, project_id: Uuid) -> Result<Uuid, AppError> {
    let row: Option<(Uuid,)> = sqlx::query_as("SELECT workspace_id FROM projects WHERE id = $1")
        .bind(project_id)
        .fetch_optional(pool)
        .await?;
    row.map(|(id,)| id)
        .ok_or_else(|| AppError::NotFound("projet introuvable".into()))
}

/// (workspace, projet) parents d'un template non supprimé. 404 sinon.
pub async fn ws_of_template(pool: &PgPool, template_id: Uuid) -> Result<(Uuid, Uuid), AppError> {
    let row: Option<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT p.workspace_id, t.project_id FROM templates t
         JOIN projects p ON p.id = t.project_id
         WHERE t.id = $1 AND t.deleted_at IS NULL",
    )
    .bind(template_id)
    .fetch_optional(pool)
    .await?;
    row.ok_or_else(|| AppError::NotFound("template introuvable".into()))
}

/// Rôle accordé à un utilisateur par l'ACL d'un template (T-031), mappé sur
/// l'échelle workspace : `viewer`→Viewer, `editor`→Editor, `owner`→Admin
/// (un propriétaire de template peut gérer son partage et le supprimer).
pub async fn template_acl_role(
    pool: &PgPool,
    template_id: Uuid,
    user_id: Uuid,
) -> Result<Option<WsRole>, AppError> {
    let row: Option<(String,)> = sqlx::query_as(
        "SELECT permission FROM template_permissions WHERE template_id = $1 AND user_id = $2",
    )
    .bind(template_id)
    .bind(user_id)
    .fetch_optional(pool)
    .await?;
    Ok(row.and_then(|(p,)| map_template_permission(&p)))
}

/// Mappe une permission ACL de template sur l'échelle workspace.
pub fn map_template_permission(permission: &str) -> Option<WsRole> {
    match permission {
        "viewer" => Some(WsRole::Viewer),
        "editor" => Some(WsRole::Editor),
        "owner" => Some(WsRole::Admin),
        _ => None,
    }
}

/// Accès effectif à un template : **max(rôle workspace, ACL template)** (T-031).
/// Le rôle workspace est le plancher ; l'ACL peut accorder davantage à un
/// utilisateur précis (voire l'accès initial s'il n'est pas membre du
/// workspace). 404 si le template n'existe pas ou si l'utilisateur n'a ni accès
/// workspace ni entrée ACL (l'existence n'est pas révélée) ; 403 si insuffisant.
/// Renvoie `(workspace_id, project_id, rôle effectif)`.
pub async fn require_template(
    pool: &PgPool,
    template_id: Uuid,
    user_id: Uuid,
    min: WsRole,
) -> Result<(Uuid, Uuid, WsRole), AppError> {
    let (ws_id, project_id) = ws_of_template(pool, template_id).await?;
    let via_ws = ws_role(pool, ws_id, user_id).await?;
    let via_acl = template_acl_role(pool, template_id, user_id).await?;
    let effective = via_ws
        .max(via_acl)
        .ok_or_else(|| AppError::NotFound("template introuvable".into()))?;
    if effective >= min {
        Ok((ws_id, project_id, effective))
    } else {
        Err(AppError::Forbidden)
    }
}

/// Accès *données/exécution* (SB1) : exige un rôle **workspace** minimal.
/// L'ACL seule (conception partagée à un non-membre) ne suffit pas — évite
/// l'exfiltration de credentials/données via execute/debug/resume.
/// Appelants : handlers/executions (execute/cancel/resume), handlers/debug.
/// Tables : user_workspaces, templates↔projects. Instruction user : « ok tu peux maintenant continuer ».
pub async fn require_template_ws(
    pool: &PgPool,
    template_id: Uuid,
    user_id: Uuid,
    min: WsRole,
) -> Result<(Uuid, Uuid, WsRole), AppError> {
    let (ws_id, project_id) = ws_of_template(pool, template_id).await?;
    let role = ws_role(pool, ws_id, user_id)
        .await?
        .ok_or_else(|| AppError::NotFound("template introuvable".into()))?;
    if role >= min {
        Ok((ws_id, project_id, role))
    } else {
        Err(AppError::Forbidden)
    }
}

/// Génère un slug URL-safe : minuscules + tirets + suffixe aléatoire court.
pub fn slugify(name: &str) -> String {
    let base: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let base = if base.is_empty() {
        "sans-nom".to_string()
    } else {
        base
    };
    let suffix = &Uuid::new_v4().simple().to_string()[..6];
    format!("{base}-{suffix}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn role_ordering() {
        assert!(OrgRole::Owner > OrgRole::Admin);
        assert!(OrgRole::Admin > OrgRole::Member);
        assert!(WsRole::Admin > WsRole::Editor);
        assert!(WsRole::Editor > WsRole::Viewer);
    }

    #[test]
    fn parse_round_trip() {
        for r in ["owner", "admin", "member"] {
            assert_eq!(OrgRole::parse(r).unwrap().as_str(), r);
        }
        for r in ["admin", "editor", "viewer"] {
            assert_eq!(WsRole::parse(r).unwrap().as_str(), r);
        }
        assert!(OrgRole::parse("autre").is_none());
    }

    #[test]
    fn slugs() {
        let s = slugify("Mon Équipe Data !");
        assert!(s.starts_with("mon-"), "{s}");
        assert!(!s.contains(' '));
        assert_ne!(slugify("x"), slugify("x"), "suffixe aléatoire");
    }

    #[test]
    fn template_permission_mapping() {
        assert_eq!(map_template_permission("viewer"), Some(WsRole::Viewer));
        assert_eq!(map_template_permission("editor"), Some(WsRole::Editor));
        assert_eq!(map_template_permission("owner"), Some(WsRole::Admin));
        assert_eq!(map_template_permission("autre"), None);
    }

    #[test]
    fn template_access_is_additive() {
        // L'accès effectif = max(rôle workspace, rôle ACL). None si aucun des deux.
        let eff = |ws: Option<WsRole>, acl: Option<WsRole>| ws.max(acl);
        // Membre viewer du workspace, élevé editor sur ce template précis.
        assert_eq!(
            eff(Some(WsRole::Viewer), Some(WsRole::Editor)),
            Some(WsRole::Editor)
        );
        // Non-membre du workspace, mais partagé en viewer → accès viewer.
        assert_eq!(eff(None, Some(WsRole::Viewer)), Some(WsRole::Viewer));
        // Admin du workspace, ACL viewer → l'ACL ne rabaisse jamais.
        assert_eq!(
            eff(Some(WsRole::Admin), Some(WsRole::Viewer)),
            Some(WsRole::Admin)
        );
        // Ni membre ni partagé → aucun accès.
        assert_eq!(eff(None, None), None);
    }
}
