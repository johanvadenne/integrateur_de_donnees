//! Droits lecture / écriture sur la hiérarchie (FT-02).

use uuid::Uuid;

use crate::error::AppError;
use crate::orgs::{is_admin, require_member};
use crate::state::{AppState, ResourceKind};

#[derive(Clone, Copy)]
pub struct Access {
    pub can_read: bool,
    pub can_write: bool,
}

impl Access {
    pub fn admin() -> Self {
        Self {
            can_read: true,
            can_write: true,
        }
    }

    pub fn none() -> Self {
        Self {
            can_read: false,
            can_write: false,
        }
    }
}

pub async fn environment_role(
    state: &AppState,
    environment_id: Uuid,
    user_id: Uuid,
) -> Result<String, AppError> {
    require_member(state, environment_id, user_id).await
}

pub async fn resource_access(
    state: &AppState,
    environment_id: Uuid,
    user_id: Uuid,
    kind: ResourceKind,
    resource_id: Uuid,
) -> Result<Access, AppError> {
    let role = environment_role(state, environment_id, user_id).await?;
    if is_admin(&role) {
        return Ok(Access::admin());
    }

    let row = sqlx::query_as::<_, (bool, bool)>(
        r#"
        SELECT can_read, can_write
        FROM resource_grants
        WHERE environment_id = $1
          AND user_id = $2
          AND kind = $3
          AND resource_id = $4
        "#,
    )
    .bind(environment_id)
    .bind(user_id)
    .bind(kind.as_str())
    .bind(resource_id)
    .fetch_optional(&state.pool)
    .await?;

    let Some((can_read, can_write)) = row else {
        return Ok(Access::none());
    };

    Ok(Access {
        can_read: can_read || can_write,
        can_write,
    })
}

pub async fn require_write(
    state: &AppState,
    environment_id: Uuid,
    user_id: Uuid,
    kind: ResourceKind,
    resource_id: Uuid,
) -> Result<(), AppError> {
    let access = resource_access(state, environment_id, user_id, kind, resource_id).await?;
    if access.can_write {
        Ok(())
    } else {
        Err(AppError::Forbidden("écriture non autorisée".into()))
    }
}

pub async fn require_read(
    state: &AppState,
    environment_id: Uuid,
    user_id: Uuid,
    kind: ResourceKind,
    resource_id: Uuid,
) -> Result<(), AppError> {
    let access = resource_access(state, environment_id, user_id, kind, resource_id).await?;
    if access.can_read {
        Ok(())
    } else {
        Err(AppError::Forbidden("lecture non autorisée".into()))
    }
}
