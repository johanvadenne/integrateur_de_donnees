//! Registry de plugins WASM (T-068/T-069) : installation, listing,
//! désinstallation par workspace.

use actix_web::{web, HttpResponse};
use base64::Engine as _;
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

use crate::auth::extractor::AuthUser;
use crate::errors::AppError;
use crate::models::Plugin;
use crate::rbac::{self, WsRole};
use crate::AppState;

/// Taille max du module WASM décodé (50 MB).
const MAX_WASM_BYTES: usize = 50 * 1024 * 1024;

#[derive(Deserialize)]
pub struct InstallPluginBody {
    pub manifest: Value,
    /// Module WASM encodé en base64 standard
    pub wasm_base64: String,
    /// Icône SVG optionnelle pour l'éditeur visuel
    pub icon_svg: Option<String>,
}

#[derive(Debug)]
struct ValidatedManifest {
    name: String,
    version: String,
    plugin_type: String,
    interface: String,
}

/// Validation du manifest (T-068).
fn validate_manifest(manifest: &Value) -> Result<ValidatedManifest, AppError> {
    let get = |key: &str| {
        manifest
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| AppError::BadRequest(format!("manifest : champ « {key} » requis")))
    };

    let name = get("name")?;
    let name_ok = name.len() <= 64
        && name
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if !name_ok {
        return Err(AppError::BadRequest(
            "manifest : name invalide (minuscules, chiffres, - et _, 64 caractères max)".into(),
        ));
    }

    let version = get("version")?;
    if version.len() > 32 {
        return Err(AppError::BadRequest(
            "manifest : version trop longue".into(),
        ));
    }

    let plugin_type = get("type")?;
    if plugin_type == "connector" {
        return Err(AppError::NotImplemented(
            "plugins connector : prévus post-v1 (accès réseau sandboxé à définir) — \
             utiliser type « transformer »"
                .into(),
        ));
    }
    if plugin_type != "transformer" {
        return Err(AppError::BadRequest(format!(
            "manifest : type inconnu « {plugin_type} » (transformer)"
        )));
    }

    let interface = get("interface")?;
    if interface != "transformer/v1" {
        return Err(AppError::BadRequest(format!(
            "manifest : interface non supportée « {interface} » (transformer/v1)"
        )));
    }

    Ok(ValidatedManifest {
        name: name.to_string(),
        version: version.to_string(),
        plugin_type: plugin_type.to_string(),
        interface: interface.to_string(),
    })
}

/// POST /api/workspaces/{id}/plugins — admin. Installe ou met à jour.
pub async fn install(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
    body: web::Json<InstallPluginBody>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let ws_id = path.into_inner();
    rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Admin).await?;

    let manifest = validate_manifest(&body.manifest)?;

    let wasm = base64::engine::general_purpose::STANDARD
        .decode(body.wasm_base64.trim())
        .map_err(|e| AppError::BadRequest(format!("wasm_base64 invalide : {e}")))?;
    if wasm.len() > MAX_WASM_BYTES {
        return Err(AppError::BadRequest(format!(
            "module trop volumineux ({} MB, max 50 MB)",
            wasm.len() / (1024 * 1024)
        )));
    }
    if !wasm.starts_with(b"\0asm") {
        return Err(AppError::BadRequest(
            "le fichier fourni n'est pas un module WebAssembly".into(),
        ));
    }

    // Stockage sous DATA_DIR/plugins/{ws}/{name}/ (volume partagé avec le moteur)
    let relative_dir = format!("plugins/{ws_id}/{}", manifest.name);
    let dir = std::path::Path::new(&state.config.data_dir).join(&relative_dir);
    std::fs::create_dir_all(&dir)
        .map_err(|e| AppError::Internal(anyhow::anyhow!("stockage plugin : {e}")))?;
    std::fs::write(dir.join("plugin.wasm"), &wasm)
        .map_err(|e| AppError::Internal(anyhow::anyhow!("écriture du module : {e}")))?;
    std::fs::write(dir.join("manifest.json"), body.manifest.to_string())
        .map_err(|e| AppError::Internal(anyhow::anyhow!("écriture du manifest : {e}")))?;
    let icon_path = match &body.icon_svg {
        Some(svg) => {
            std::fs::write(dir.join("icon.svg"), svg)
                .map_err(|e| AppError::Internal(anyhow::anyhow!("écriture de l'icône : {e}")))?;
            Some(format!("{relative_dir}/icon.svg"))
        }
        None => None,
    };

    let plugin: Plugin = sqlx::query_as(
        "INSERT INTO plugins
            (workspace_id, name, version, plugin_type, interface, manifest,
             wasm_path, icon_path, installed_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
         ON CONFLICT (workspace_id, name) DO UPDATE SET
            version = EXCLUDED.version,
            plugin_type = EXCLUDED.plugin_type,
            interface = EXCLUDED.interface,
            manifest = EXCLUDED.manifest,
            wasm_path = EXCLUDED.wasm_path,
            icon_path = EXCLUDED.icon_path,
            installed_by = EXCLUDED.installed_by,
            updated_at = now()
         RETURNING id, workspace_id, name, version, plugin_type, interface,
                   manifest, installed_by, created_at",
    )
    .bind(ws_id)
    .bind(&manifest.name)
    .bind(&manifest.version)
    .bind(&manifest.plugin_type)
    .bind(&manifest.interface)
    .bind(&body.manifest)
    .bind(format!("{relative_dir}/plugin.wasm"))
    .bind(icon_path)
    .bind(user.0.sub)
    .fetch_one(pool)
    .await?;

    crate::audit::record(
        pool,
        Some(ws_id),
        Some(user.0.sub),
        "install",
        "plugin",
        Some(plugin.id.to_string()),
        serde_json::json!({ "name": plugin.name, "version": plugin.version }),
    )
    .await;
    Ok(HttpResponse::Created().json(plugin))
}

/// GET /api/workspaces/{id}/plugins — viewer+.
pub async fn list(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let ws_id = path.into_inner();
    rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Viewer).await?;

    let plugins: Vec<Plugin> = sqlx::query_as(
        "SELECT id, workspace_id, name, version, plugin_type, interface,
                manifest, installed_by, created_at
         FROM plugins WHERE workspace_id = $1 ORDER BY name",
    )
    .bind(ws_id)
    .fetch_all(pool)
    .await?;
    Ok(HttpResponse::Ok().json(plugins))
}

/// DELETE /api/workspaces/{id}/plugins/{plugin_id} — admin.
pub async fn uninstall(
    state: web::Data<AppState>,
    user: AuthUser,
    path: web::Path<(Uuid, Uuid)>,
) -> Result<HttpResponse, AppError> {
    let pool = state.pool()?;
    let (ws_id, plugin_id) = path.into_inner();
    rbac::require_ws(pool, ws_id, user.0.sub, WsRole::Admin).await?;

    let row: Option<(String,)> =
        sqlx::query_as("DELETE FROM plugins WHERE id = $1 AND workspace_id = $2 RETURNING name")
            .bind(plugin_id)
            .bind(ws_id)
            .fetch_optional(pool)
            .await?;
    let (name,) = row.ok_or_else(|| AppError::NotFound("plugin introuvable".into()))?;

    // Supprime les fichiers (répertoire construit depuis des valeurs validées)
    let dir = std::path::Path::new(&state.config.data_dir)
        .join("plugins")
        .join(ws_id.to_string())
        .join(&name);
    if let Err(e) = std::fs::remove_dir_all(&dir) {
        tracing::warn!("suppression des fichiers du plugin {name} : {e}");
    }
    crate::audit::record(
        pool,
        Some(ws_id),
        Some(user.0.sub),
        "uninstall",
        "plugin",
        Some(plugin_id.to_string()),
        serde_json::json!({ "name": name }),
    )
    .await;
    Ok(HttpResponse::NoContent().finish())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn manifest(overrides: Value) -> Value {
        let mut base = json!({
            "name": "uppercase",
            "version": "1.0.0",
            "type": "transformer",
            "interface": "transformer/v1"
        });
        if let (Some(base_obj), Some(over)) = (base.as_object_mut(), overrides.as_object()) {
            for (k, v) in over {
                base_obj.insert(k.clone(), v.clone());
            }
        }
        base
    }

    #[test]
    fn valid_manifest_accepted() {
        let v = validate_manifest(&manifest(json!({}))).unwrap();
        assert_eq!(v.name, "uppercase");
        assert_eq!(v.interface, "transformer/v1");
    }

    #[test]
    fn bad_names_rejected() {
        for bad in ["", "UPPER", "a b", "-start", "é", &"x".repeat(65)] {
            assert!(
                validate_manifest(&manifest(json!({ "name": bad }))).is_err(),
                "accepté à tort : {bad}"
            );
        }
    }

    #[test]
    fn connector_type_not_implemented_yet() {
        let err = validate_manifest(&manifest(json!({ "type": "connector" }))).unwrap_err();
        assert!(matches!(err, AppError::NotImplemented(_)));
    }

    #[test]
    fn unknown_interface_rejected() {
        assert!(validate_manifest(&manifest(json!({ "interface": "connector/v1" }))).is_err());
        assert!(validate_manifest(&manifest(json!({ "interface": "" }))).is_err());
    }
}
