//! Résolution des variables injectables `{{...}}` (T-079).
//!
//! - `{{var.nom}}` : variables de template (defaults) surchargées à l'exécution
//! - `{{env.NOM}}` : variables d'environnement du serveur moteur
//! - `{{sys.nom}}` : valeurs système (execution_id, current_date, …)

use std::collections::HashMap;

use serde_json::Value;

use crate::template::Template;

pub struct VarContext {
    pub vars: HashMap<String, String>,
    pub sys: HashMap<String, String>,
}

impl VarContext {
    /// Fusionne les defaults du template avec les overrides de la requête.
    pub fn build(
        template: &Template,
        overrides: &HashMap<String, String>,
        execution_id: &str,
    ) -> Self {
        let mut vars = HashMap::new();
        for (name, def) in &template.variables {
            if let Some(default) = &def.default {
                vars.insert(name.clone(), value_to_string(default));
            }
        }
        for (name, value) in overrides {
            vars.insert(name.clone(), value.clone());
        }

        let now = chrono_like_now();
        let sys = HashMap::from([
            ("execution_id".to_string(), execution_id.to_string()),
            ("current_date".to_string(), now.0),
            ("current_timestamp".to_string(), now.1),
        ]);
        Self { vars, sys }
    }

    /// Substitue récursivement les placeholders dans une config de nœud.
    pub fn substitute(&self, config: &Value) -> anyhow::Result<Value> {
        Ok(match config {
            Value::String(s) => Value::String(self.substitute_str(s)?),
            Value::Array(items) => Value::Array(
                items
                    .iter()
                    .map(|v| self.substitute(v))
                    .collect::<anyhow::Result<_>>()?,
            ),
            Value::Object(map) => Value::Object(
                map.iter()
                    .map(|(k, v)| Ok((k.clone(), self.substitute(v)?)))
                    .collect::<anyhow::Result<_>>()?,
            ),
            other => other.clone(),
        })
    }

    fn substitute_str(&self, input: &str) -> anyhow::Result<String> {
        let mut out = String::with_capacity(input.len());
        let mut rest = input;
        while let Some(start) = rest.find("{{") {
            let Some(end_rel) = rest[start..].find("}}") else {
                anyhow::bail!("placeholder non fermé dans : {input}");
            };
            let end = start + end_rel;
            out.push_str(&rest[..start]);
            let inner = rest[start + 2..end].trim();
            out.push_str(&self.lookup(inner)?);
            rest = &rest[end + 2..];
        }
        out.push_str(rest);
        Ok(out)
    }

    fn lookup(&self, key: &str) -> anyhow::Result<String> {
        if let Some(name) = key.strip_prefix("var.") {
            return self
                .vars
                .get(name)
                .cloned()
                .ok_or_else(|| anyhow::anyhow!("variable de template inconnue : {name}"));
        }
        if let Some(name) = key.strip_prefix("env.") {
            if !env_allowed(name) {
                anyhow::bail!(
                    "variable d'environnement non autorisée : {name} \
                     (définir ENGINE_ENV_ALLOWLIST, ex. API_TOKEN,DB_HOST)"
                );
            }
            return std::env::var(name)
                .map_err(|_| anyhow::anyhow!("variable d'environnement absente : {name}"));
        }
        if let Some(name) = key.strip_prefix("sys.") {
            return self
                .sys
                .get(name)
                .cloned()
                .ok_or_else(|| anyhow::anyhow!("variable système inconnue : {name}"));
        }
        anyhow::bail!("placeholder invalide : {{{{{key}}}}} (attendu var./env./sys.)")
    }
}

/// Allowlist `ENGINE_ENV_ALLOWLIST` (noms séparés par des virgules). Vide = aucun
/// `{{env.*}}` n'est résolu (S11 — empêche la lecture des secrets du processus).
fn env_allowed(name: &str) -> bool {
    let Ok(raw) = std::env::var("ENGINE_ENV_ALLOWLIST") else {
        return false;
    };
    raw.split(',')
        .map(str::trim)
        .any(|entry| !entry.is_empty() && entry == name)
}

fn value_to_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// (date ISO, timestamp ISO) sans dépendre de chrono côté moteur.
fn chrono_like_now() -> (String, String) {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let secs = now.as_secs();
    // Conversion civile UTC (algorithme de Howard Hinnant, jours depuis l'epoch)
    let days = (secs / 86_400) as i64;
    let (y, m, d) = civil_from_days(days);
    let (hh, mm, ss) = ((secs % 86_400) / 3600, (secs % 3600) / 60, secs % 60);
    (
        format!("{y:04}-{m:02}-{d:02}"),
        format!("{y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}Z"),
    )
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn template_with_var() -> Template {
        Template::parse(
            &json!({
                "variables": { "table": { "type": "string", "default": "users" } },
                "nodes": [{ "id": "a", "type": "x" }]
            })
            .to_string(),
        )
        .unwrap()
    }

    #[test]
    fn defaults_and_overrides() {
        let t = template_with_var();
        let ctx = VarContext::build(&t, &HashMap::new(), "exec-1");
        assert_eq!(
            ctx.substitute(&json!({ "target": "{{var.table}}" }))
                .unwrap(),
            json!({ "target": "users" })
        );

        let overrides = HashMap::from([("table".to_string(), "clients".to_string())]);
        let ctx = VarContext::build(&t, &overrides, "exec-1");
        assert_eq!(
            ctx.substitute(&json!({ "target": "{{var.table}}" }))
                .unwrap(),
            json!({ "target": "clients" })
        );
    }

    #[test]
    fn sys_vars_and_nesting() {
        let t = template_with_var();
        let ctx = VarContext::build(&t, &HashMap::new(), "exec-42");
        let out = ctx
            .substitute(&json!({ "deep": [{ "id": "{{sys.execution_id}}" }] }))
            .unwrap();
        assert_eq!(out, json!({ "deep": [{ "id": "exec-42" }] }));
        let date = ctx.sys.get("current_date").unwrap();
        assert_eq!(date.len(), 10, "format YYYY-MM-DD : {date}");
    }

    #[test]
    fn unknown_var_fails() {
        let t = template_with_var();
        let ctx = VarContext::build(&t, &HashMap::new(), "e");
        assert!(ctx.substitute(&json!("{{var.absente}}")).is_err());
        assert!(ctx.substitute(&json!("{{bidule.x}}")).is_err());
        assert!(ctx.substitute(&json!("{{var.table")).is_err());
    }
}
