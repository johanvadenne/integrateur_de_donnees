//! Flatten documents JSON → lignes tabulaires (headers = union des clés top-level).

use serde_json::Value;

use crate::error::AppError;

pub fn cell_string(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        other => other.to_string(),
    }
}

/// Convertit une liste d’objets JSON en tableau (ligne 0 = headers).
pub fn docs_to_tabular(docs: &[Value]) -> Vec<Vec<String>> {
    if docs.is_empty() {
        return Vec::new();
    }
    let mut headers: Vec<String> = Vec::new();
    for doc in docs {
        if let Some(obj) = doc.as_object() {
            for k in obj.keys() {
                if !headers.iter().any(|h| h == k) {
                    headers.push(k.clone());
                }
            }
        }
    }
    if headers.is_empty() {
        headers.push("value".into());
        let mut out = vec![headers.clone()];
        for doc in docs {
            out.push(vec![cell_string(doc)]);
        }
        return out;
    }
    let mut out = Vec::with_capacity(docs.len() + 1);
    out.push(headers.clone());
    for doc in docs {
        let row: Vec<String> = headers
            .iter()
            .map(|h| {
                doc.as_object()
                    .and_then(|o| o.get(h))
                    .map(cell_string)
                    .unwrap_or_default()
            })
            .collect();
        out.push(row);
    }
    out
}

/// Lignes tabulaires (headers + data) → documents JSON objets.
pub fn tabular_to_docs(headers: &[String], rows: &[Vec<String>]) -> Result<Vec<Value>, AppError> {
    if headers.is_empty() {
        return Err(AppError::BadRequest("aucune colonne cible".into()));
    }
    let mut docs = Vec::with_capacity(rows.len());
    for row in rows {
        let mut obj = serde_json::Map::new();
        for (i, name) in headers.iter().enumerate() {
            let raw = row.get(i).map(|s| s.as_str()).unwrap_or("");
            let val = if raw.is_empty() {
                Value::Null
            } else if let Ok(n) = raw.parse::<i64>() {
                Value::Number(n.into())
            } else if let Ok(f) = raw.parse::<f64>() {
                serde_json::Number::from_f64(f)
                    .map(Value::Number)
                    .unwrap_or_else(|| Value::String(raw.to_string()))
            } else if raw.eq_ignore_ascii_case("true") {
                Value::Bool(true)
            } else if raw.eq_ignore_ascii_case("false") {
                Value::Bool(false)
            } else if (raw.starts_with('{') && raw.ends_with('}'))
                || (raw.starts_with('[') && raw.ends_with(']'))
            {
                serde_json::from_str(raw).unwrap_or_else(|_| Value::String(raw.to_string()))
            } else {
                Value::String(raw.to_string())
            };
            obj.insert(name.clone(), val);
        }
        docs.push(Value::Object(obj));
    }
    Ok(docs)
}

pub fn cfg_str(merged: &Value, key: &str) -> Option<String> {
    merged
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

pub fn cfg_port(merged: &Value, default: u16) -> u16 {
    merged
        .get("port")
        .and_then(Value::as_u64)
        .unwrap_or(default as u64)
        .clamp(1, 65535) as u16
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn flatten_union_keys() {
        let docs = vec![json!({"a": 1, "b": "x"}), json!({"b": "y", "c": true})];
        let t = docs_to_tabular(&docs);
        assert_eq!(t[0], vec!["a", "b", "c"]);
        assert_eq!(t[1][0], "1");
        assert_eq!(t[2][2], "true");
    }

    #[test]
    fn roundtrip_docs() {
        let headers = vec!["id".into(), "name".into()];
        let rows = vec![vec!["1".into(), "alice".into()]];
        let docs = tabular_to_docs(&headers, &rows).unwrap();
        assert_eq!(docs[0]["id"], json!(1));
        assert_eq!(docs[0]["name"], json!("alice"));
    }
}
