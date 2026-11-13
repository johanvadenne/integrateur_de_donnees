//! Connecteur fichiers locaux — lecture sandboxée sous `root_path`.

use std::path::{Component, Path, PathBuf};

use serde::Serialize;
use serde_json::Value;
use tokio::fs;

use crate::error::AppError;

#[derive(Debug, Serialize)]
pub struct DirEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
}

fn root_path(p: &Value) -> Result<PathBuf, AppError> {
    let root = p
        .get("root_path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::BadRequest("chemin racine requis".into()))?;
    Ok(PathBuf::from(root))
}

/// Résout `relative` sous `root` sans sortie de sandbox (`..`, absolu, etc.).
fn resolve_under_root(root: &Path, relative: &str) -> Result<PathBuf, AppError> {
    let rel = relative.trim();
    if rel.is_empty() {
        return Err(AppError::BadRequest("chemin distant requis".into()));
    }
    let rel_path = Path::new(rel);
    if rel_path.is_absolute() {
        return Err(AppError::BadRequest(
            "chemin relatif requis (pas de chemin absolu)".into(),
        ));
    }
    for component in rel_path.components() {
        match component {
            Component::Normal(_) | Component::CurDir => {}
            _ => {
                return Err(AppError::BadRequest(
                    "chemin invalide (pas de .. ni de préfixe)".into(),
                ));
            }
        }
    }
    let joined = root.join(rel_path);
    let canonical_root = root
        .canonicalize()
        .map_err(|e| AppError::BadRequest(format!("racine inaccessible : {e}")))?;
    // Si le fichier n'existe pas encore, canonicalize échoue — on vérifie le parent.
    let canonical = if joined.exists() {
        joined
            .canonicalize()
            .map_err(|e| AppError::BadRequest(format!("chemin inaccessible : {e}")))?
    } else {
        return Err(AppError::BadRequest(format!(
            "fichier introuvable : {}",
            joined.display()
        )));
    };
    if !canonical.starts_with(&canonical_root) {
        return Err(AppError::BadRequest(
            "chemin hors de la zone autorisée".into(),
        ));
    }
    Ok(canonical)
}

/// Comme `resolve_under_root`, mais autorise un fichier absent (parent sous la racine).
fn resolve_writable_under_root(root: &Path, relative: &str) -> Result<PathBuf, AppError> {
    let rel = relative.trim();
    if rel.is_empty() {
        return Err(AppError::BadRequest("chemin distant requis".into()));
    }
    let rel_path = Path::new(rel);
    if rel_path.is_absolute() {
        return Err(AppError::BadRequest(
            "chemin relatif requis (pas de chemin absolu)".into(),
        ));
    }
    for component in rel_path.components() {
        match component {
            Component::Normal(_) | Component::CurDir => {}
            _ => {
                return Err(AppError::BadRequest(
                    "chemin invalide (pas de .. ni de préfixe)".into(),
                ));
            }
        }
    }
    let joined = root.join(rel_path);
    let canonical_root = root
        .canonicalize()
        .map_err(|e| AppError::BadRequest(format!("racine inaccessible : {e}")))?;
    if joined.exists() {
        let canonical = joined
            .canonicalize()
            .map_err(|e| AppError::BadRequest(format!("chemin inaccessible : {e}")))?;
        if !canonical.starts_with(&canonical_root) {
            return Err(AppError::BadRequest(
                "chemin hors de la zone autorisée".into(),
            ));
        }
        return Ok(canonical);
    }
    let parent = joined.parent().unwrap_or(root);
    let canonical_parent = if parent.exists() {
        parent
            .canonicalize()
            .map_err(|e| AppError::BadRequest(format!("dossier parent inaccessible : {e}")))?
    } else {
        return Err(AppError::BadRequest(format!(
            "dossier parent introuvable : {}",
            parent.display()
        )));
    };
    if !canonical_parent.starts_with(&canonical_root) {
        return Err(AppError::BadRequest(
            "chemin hors de la zone autorisée".into(),
        ));
    }
    Ok(joined)
}

pub async fn test(p: &Value) -> Result<String, AppError> {
    let root = root_path(p)?;
    let meta = fs::metadata(&root)
        .await
        .map_err(|e| AppError::BadRequest(format!("racine inaccessible : {e}")))?;
    if !meta.is_dir() {
        return Err(AppError::BadRequest(
            "root_path doit être un dossier".into(),
        ));
    }
    Ok(format!("Dossier local accessible ({})", root.display()))
}

pub async fn read(p: &Value, path: &str) -> Result<Vec<u8>, AppError> {
    let root = root_path(p)?;
    let full = resolve_under_root(&root, path)?;
    let meta = fs::metadata(&full)
        .await
        .map_err(|e| AppError::BadRequest(format!("lecture impossible : {e}")))?;
    if !meta.is_file() {
        return Err(AppError::BadRequest("le chemin n'est pas un fichier".into()));
    }
    fs::read(&full)
        .await
        .map_err(|e| AppError::BadRequest(format!("lecture fichier : {e}")))
}

pub async fn write(p: &Value, path: &str, bytes: &[u8]) -> Result<(), AppError> {
    let root = root_path(p)?;
    let full = resolve_writable_under_root(&root, path)?;
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent)
            .await
            .map_err(|e| AppError::BadRequest(format!("création dossier : {e}")))?;
    }
    fs::write(&full, bytes)
        .await
        .map_err(|e| AppError::BadRequest(format!("écriture fichier : {e}")))
}

fn resolve_dir_under_root(root: &Path, relative: &str) -> Result<PathBuf, AppError> {
    let rel = relative.trim();
    if rel.is_empty() || rel == "." {
        return root
            .canonicalize()
            .map_err(|e| AppError::BadRequest(format!("racine inaccessible : {e}")));
    }
    resolve_under_root(root, rel).and_then(|p| {
        if p.is_dir() {
            Ok(p)
        } else {
            Err(AppError::BadRequest("le chemin n'est pas un dossier".into()))
        }
    })
}

pub async fn list(p: &Value, path: &str) -> Result<Vec<DirEntry>, AppError> {
    let root = root_path(p)?;
    let dir = resolve_dir_under_root(&root, path)?;
    let canonical_root = root
        .canonicalize()
        .map_err(|e| AppError::BadRequest(format!("racine inaccessible : {e}")))?;

    let mut entries = Vec::new();
    let mut rd = fs::read_dir(&dir)
        .await
        .map_err(|e| AppError::BadRequest(format!("listage : {e}")))?;
    while let Some(entry) = rd
        .next_entry()
        .await
        .map_err(|e| AppError::BadRequest(format!("listage : {e}")))?
    {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let meta = entry
            .metadata()
            .await
            .map_err(|e| AppError::BadRequest(format!("métadonnées : {e}")))?;
        let full = entry.path();
        let rel = full
            .strip_prefix(&canonical_root)
            .unwrap_or(&full)
            .to_string_lossy()
            .replace('\\', "/");
        entries.push(DirEntry {
            name,
            path: rel,
            is_dir: meta.is_dir(),
        });
    }
    entries.sort_by(|a, b| match (a.is_dir, b.is_dir) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
    });
    Ok(entries)
}

/// Navigation FS hôte pour choisir une racine (bornée à BORDERFLOW_BROWSE_ROOT).
pub fn browse_root() -> PathBuf {
    if let Ok(p) = std::env::var("BORDERFLOW_BROWSE_ROOT") {
        return PathBuf::from(p);
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home);
    }
    PathBuf::from(".")
}

pub async fn list_host(relative: &str) -> Result<(String, String, Vec<DirEntry>), AppError> {
    let root = browse_root()
        .canonicalize()
        .map_err(|e| AppError::BadRequest(format!("racine de parcours inaccessible : {e}")))?;
    let target = if relative.trim().is_empty() || relative == "." {
        root.clone()
    } else {
        let resolved = resolve_under_root(&root, relative)?;
        if !resolved.is_dir() {
            return Err(AppError::BadRequest("le chemin n'est pas un dossier".into()));
        }
        resolved
    };

    let current_rel = target
        .strip_prefix(&root)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();
    let current_abs = target.to_string_lossy().replace('\\', "/");

    let mut entries = Vec::new();
    let mut rd = fs::read_dir(&target)
        .await
        .map_err(|e| AppError::BadRequest(format!("listage : {e}")))?;
    while let Some(entry) = rd
        .next_entry()
        .await
        .map_err(|e| AppError::BadRequest(format!("listage : {e}")))?
    {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let meta = entry
            .metadata()
            .await
            .map_err(|e| AppError::BadRequest(format!("métadonnées : {e}")))?;
        if !meta.is_dir() {
            continue;
        }
        let rel = if current_rel.is_empty() {
            name.clone()
        } else {
            format!("{current_rel}/{name}")
        };
        entries.push(DirEntry {
            name,
            path: rel,
            is_dir: true,
        });
    }
    entries.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok((current_abs, current_rel, entries))
}

/// Ouvre l’explorateur système (kdialog / zenity / yad) pour choisir un dossier
/// sous `BORDERFLOW_BROWSE_ROOT` (ou `$HOME`).
pub async fn pick_host_directory() -> Result<String, AppError> {
    let root = browse_root()
        .canonicalize()
        .map_err(|e| AppError::BadRequest(format!("racine de parcours inaccessible : {e}")))?;
    let start = root.clone();
    let picked = tokio::task::spawn_blocking(move || native_pick_directory(&start))
        .await
        .map_err(|_| AppError::Internal)??;

    let canonical = PathBuf::from(&picked)
        .canonicalize()
        .map_err(|e| AppError::BadRequest(format!("dossier inaccessible : {e}")))?;
    if !canonical.is_dir() {
        return Err(AppError::BadRequest("le chemin n'est pas un dossier".into()));
    }
    if !canonical.starts_with(&root) {
        return Err(AppError::BadRequest(
            "dossier hors de la zone autorisée".into(),
        ));
    }
    Ok(canonical.to_string_lossy().replace('\\', "/"))
}

fn native_pick_directory(start: &Path) -> Result<String, AppError> {
    let start_s = start.to_string_lossy().to_string();
    let attempts: [(&str, Vec<String>); 3] = [
        (
            "kdialog",
            vec![
                "--getexistingdirectory".into(),
                start_s.clone(),
                "--title".into(),
                "Choisir le dossier racine".into(),
            ],
        ),
        (
            "zenity",
            vec![
                "--file-selection".into(),
                "--directory".into(),
                format!("--filename={}/", start_s.trim_end_matches('/')),
                "--title=Choisir le dossier racine".into(),
            ],
        ),
        (
            "yad",
            vec![
                "--file".into(),
                "--directory".into(),
                format!("--filename={}/", start_s.trim_end_matches('/')),
                "--title=Choisir le dossier racine".into(),
            ],
        ),
    ];

    for (bin, args) in &attempts {
        let output = match std::process::Command::new(bin).args(args).output() {
            Ok(o) => o,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => {
                return Err(AppError::BadRequest(
                    "explorateur système indisponible".into(),
                ));
            }
        };
        if !output.status.success() {
            return Err(AppError::Cancelled);
        }
        let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if path.is_empty() {
            return Err(AppError::Cancelled);
        }
        return Ok(path);
    }

    Err(AppError::BadRequest(
        "explorateur système indisponible".into(),
    ))
}
