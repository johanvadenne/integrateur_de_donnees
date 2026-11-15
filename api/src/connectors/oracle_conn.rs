//! Connecteur Oracle (FT-35 v0).
//! Activer `--features oracle` et installer Oracle Instant Client pour le runtime réel.

use serde_json::Value;

use crate::error::AppError;

#[cfg(feature = "oracle")]
mod native {
    use super::*;
    use crate::egress;
    use oracle::{Connection, SqlValue};

    fn cfg_str(merged: &Value, key: &str) -> Option<String> {
        merged
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    }

    pub fn quote_ident(raw: &str) -> Result<String, AppError> {
        let raw = raw.trim();
        if raw.is_empty() {
            return Err(AppError::BadRequest("identifiant SQL vide".into()));
        }
        let parts: Vec<&str> = raw.split('.').map(str::trim).filter(|p| !p.is_empty()).collect();
        if parts.is_empty() || parts.len() > 2 {
            return Err(AppError::BadRequest(format!(
                "identifiant invalide « {raw} »"
            )));
        }
        let mut out = String::new();
        for (i, part) in parts.iter().enumerate() {
            if !part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
            {
                return Err(AppError::BadRequest(format!(
                    "identifiant invalide « {part} »"
                )));
            }
            if i > 0 {
                out.push('.');
            }
            out.push('"');
            out.push_str(&part.replace('"', "\"\""));
            out.push('"');
        }
        Ok(out)
    }

    pub fn assert_read_query(sql: &str) -> Result<(), AppError> {
        let q = sql.trim().trim_end_matches(';');
        let lower = q.to_ascii_lowercase();
        if !(lower.starts_with("select") || lower.starts_with("with")) {
            return Err(AppError::BadRequest(
                "lecture Oracle : seules les requêtes SELECT/WITH sont autorisées".into(),
            ));
        }
        Ok(())
    }

    pub fn build_read_sql(
        table: Option<&str>,
        query: Option<&str>,
        limit: Option<u64>,
    ) -> Result<String, AppError> {
        if let Some(q) = query.map(str::trim).filter(|s| !s.is_empty()) {
            assert_read_query(q)?;
            return Ok(q.trim_end_matches(';').to_string());
        }
        let table = table
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| AppError::BadRequest("table ou query requis".into()))?;
        let ident = quote_ident(table)?;
        Ok(match limit {
            Some(n) => format!("SELECT * FROM {ident} FETCH FIRST {n} ROWS ONLY"),
            None => format!("SELECT * FROM {ident}"),
        })
    }

    pub fn build_insert_sql(table: &str, columns: &[String]) -> Result<String, AppError> {
        let ident = quote_ident(table)?;
        let cols: Result<Vec<_>, _> = columns.iter().map(|c| quote_ident(c)).collect();
        let cols = cols?;
        let placeholders = (1..=cols.len())
            .map(|i| format!(":{i}"))
            .collect::<Vec<_>>()
            .join(", ");
        Ok(format!(
            "INSERT INTO {ident} ({}) VALUES ({placeholders})",
            cols.join(", ")
        ))
    }

    fn connect(merged: &Value) -> Result<Connection, AppError> {
        let host = cfg_str(merged, "host").ok_or_else(|| AppError::BadRequest("host requis".into()))?;
        let port = merged
            .get("port")
            .and_then(Value::as_u64)
            .unwrap_or(1521)
            .clamp(1, 65535) as u16;
        egress::validate_outbound_host(&host, port)?;
        let user = cfg_str(merged, "user")
            .ok_or_else(|| AppError::BadRequest("utilisateur requis".into()))?;
        let password = merged
            .get("password")
            .and_then(Value::as_str)
            .unwrap_or("");
        let connect_str = if let Some(svc) = cfg_str(merged, "service_name") {
            format!("//{host}:{port}/{svc}")
        } else if let Some(sid) = cfg_str(merged, "sid") {
            format!("//{host}:{port}/{sid}")
        } else {
            return Err(AppError::BadRequest(
                "service_name ou sid Oracle requis".into(),
            ));
        };
        Connection::connect(user, password, connect_str)
            .map_err(|e| AppError::BadRequest(format!("connexion Oracle : {e}")))
    }

    pub async fn test(merged: &Value) -> Result<String, AppError> {
        let merged = merged.clone();
        tokio::task::spawn_blocking(move || {
            let conn = connect(&merged)?;
            let row = conn
                .query_row_as::<i32>("SELECT 1 FROM DUAL", &[])
                .map_err(|e| AppError::BadRequest(format!("test Oracle : {e}")))?;
            Ok(format!("Oracle OK (SELECT 1 = {row})"))
        })
        .await
        .map_err(|_| AppError::Internal)?
    }

    pub async fn read_tabular(
        merged: &Value,
        table: Option<&str>,
        query: Option<&str>,
        limit: Option<u64>,
    ) -> Result<Vec<Vec<String>>, AppError> {
        let sql = build_read_sql(table, query, limit)?;
        let merged = merged.clone();
        tokio::task::spawn_blocking(move || {
            let conn = connect(&merged)?;
            let rows = conn
                .query(&sql, &[])
                .map_err(|e| AppError::BadRequest(format!("requête Oracle : {e}")))?;
            let mut out: Vec<Vec<String>> = Vec::new();
            let mut headers: Option<Vec<String>> = None;
            for row_res in rows {
                let row = row_res.map_err(|e| AppError::BadRequest(format!("ligne Oracle : {e}")))?;
                if headers.is_none() {
                    let cols = row.column_info();
                    headers = Some(cols.iter().map(|c| c.name().to_string()).collect());
                    out.push(headers.clone().unwrap());
                }
                let n = headers.as_ref().unwrap().len();
                let mut cells = Vec::with_capacity(n);
                for i in 0..n {
                    let v: SqlValue = row.get(i).unwrap_or(SqlValue::Null);
                    cells.push(match v {
                        SqlValue::Null => String::new(),
                        other => other.to_string(),
                    });
                }
                out.push(cells);
            }
            if out.is_empty() {
                if let Some(h) = headers {
                    out.push(h);
                }
            }
            Ok(out)
        })
        .await
        .map_err(|_| AppError::Internal)?
    }

    pub async fn write_rows(
        merged: &Value,
        table: &str,
        headers: &[String],
        rows: &[Vec<String>],
        truncate: bool,
    ) -> Result<usize, AppError> {
        let insert_sql = build_insert_sql(table, headers)?;
        let path_table = table.to_string();
        let headers = headers.to_vec();
        let rows = rows.to_vec();
        let merged = merged.clone();
        tokio::task::spawn_blocking(move || {
            let conn = connect(&merged)?;
            if truncate {
                let ident = quote_ident(&path_table)?;
                conn.execute(&format!("TRUNCATE TABLE {ident}"), &[])
                    .map_err(|e| AppError::BadRequest(format!("TRUNCATE : {e}")))?;
            }
            let mut written = 0usize;
            for row in &rows {
                let binds: Vec<&str> = (0..headers.len())
                    .map(|i| row.get(i).map(|s| s.as_str()).unwrap_or(""))
                    .collect();
                let params: Vec<&dyn oracle::sql_type::ToSql> =
                    binds.iter().map(|s| s as &dyn oracle::sql_type::ToSql).collect();
                conn.execute(&insert_sql, &params)
                    .map_err(|e| AppError::BadRequest(format!("INSERT Oracle : {e}")))?;
                written += 1;
            }
            Ok(written)
        })
        .await
        .map_err(|_| AppError::Internal)?
    }
}

#[cfg(not(feature = "oracle"))]
mod stub {
    use super::*;

    pub fn quote_ident(raw: &str) -> Result<String, AppError> {
        let raw = raw.trim();
        if raw.is_empty() {
            return Err(AppError::BadRequest("identifiant SQL vide".into()));
        }
        Ok(format!("\"{}\"", raw.replace('"', "\"\"")))
    }

    pub fn assert_read_query(sql: &str) -> Result<(), AppError> {
        let lower = sql.trim().to_ascii_lowercase();
        if !(lower.starts_with("select") || lower.starts_with("with")) {
            return Err(AppError::BadRequest(
                "lecture Oracle : seules les requêtes SELECT/WITH sont autorisées".into(),
            ));
        }
        Ok(())
    }

    pub fn build_read_sql(
        table: Option<&str>,
        query: Option<&str>,
        limit: Option<u64>,
    ) -> Result<String, AppError> {
        if let Some(q) = query.map(str::trim).filter(|s| !s.is_empty()) {
            assert_read_query(q)?;
            return Ok(q.trim_end_matches(';').to_string());
        }
        let table = table
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| AppError::BadRequest("table ou query requis".into()))?;
        let ident = quote_ident(table)?;
        Ok(match limit {
            Some(n) => format!("SELECT * FROM {ident} FETCH FIRST {n} ROWS ONLY"),
            None => format!("SELECT * FROM {ident}"),
        })
    }

    pub fn build_insert_sql(table: &str, columns: &[String]) -> Result<String, AppError> {
        let ident = quote_ident(table)?;
        let cols: Result<Vec<_>, _> = columns.iter().map(|c| quote_ident(c)).collect();
        let cols = cols?;
        let placeholders = (1..=cols.len())
            .map(|i| format!(":{i}"))
            .collect::<Vec<_>>()
            .join(", ");
        Ok(format!(
            "INSERT INTO {ident} ({}) VALUES ({placeholders})",
            cols.join(", ")
        ))
    }

    fn unavailable() -> AppError {
        AppError::BadRequest(
            "Oracle : compiler l’API avec --features oracle et installer Oracle Instant Client"
                .into(),
        )
    }

    pub async fn test(_merged: &Value) -> Result<String, AppError> {
        Err(unavailable())
    }

    pub async fn read_tabular(
        _merged: &Value,
        _table: Option<&str>,
        _query: Option<&str>,
        _limit: Option<u64>,
    ) -> Result<Vec<Vec<String>>, AppError> {
        Err(unavailable())
    }

    pub async fn write_rows(
        _merged: &Value,
        _table: &str,
        _headers: &[String],
        _rows: &[Vec<String>],
        _truncate: bool,
    ) -> Result<usize, AppError> {
        Err(unavailable())
    }
}

#[cfg(feature = "oracle")]
pub use native::*;
#[cfg(not(feature = "oracle"))]
pub use stub::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quote_and_gate() {
        assert!(quote_ident("clients").is_ok());
        assert!(assert_read_query("SELECT 1 FROM DUAL").is_ok());
        assert!(assert_read_query("DELETE FROM t").is_err());
        let sql = build_read_sql(Some("t"), None, Some(2)).unwrap();
        assert!(sql.contains("FETCH FIRST 2"));
        let ins = build_insert_sql("t", &["a".into()]).unwrap();
        assert!(ins.contains(":1"));
    }
}
