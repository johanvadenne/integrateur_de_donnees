//! Connecteur Microsoft SQL Server (T-064) via tiberius.
//! Config (fusionnée avec la connexion) : `{ "host", "port", "database",
//! "user", "password", "operation": "read|write", "query"|"table", "limit",
//! "mode": "insert", "conflict_key" }`. Placeholders `@P1…` (spécifique TDS).

use std::collections::HashMap;

use serde_json::{json, Value};
use tiberius::{AuthMethod, Client, Config, Query, Row};
use tokio::net::TcpStream;
use tokio_util::compat::TokioAsyncWriteCompatExt;

use super::{quote_ident, resolve_connection, single};
use crate::nodes::{Batch, Outputs};

/// Ouvre une session SQL Server depuis les paramètres fusionnés.
pub(crate) async fn connect(
    params: &Value,
) -> anyhow::Result<Client<tokio_util::compat::Compat<TcpStream>>> {
    let mut cfg = Config::new();
    cfg.host(
        params
            .get("host")
            .and_then(Value::as_str)
            .unwrap_or("localhost"),
    );
    cfg.port(params.get("port").and_then(Value::as_u64).unwrap_or(1433) as u16);
    if let Some(db) = params.get("database").and_then(Value::as_str) {
        cfg.database(db);
    }
    let user = params.get("user").and_then(Value::as_str).unwrap_or("sa");
    let password = params.get("password").and_then(Value::as_str).unwrap_or("");
    cfg.authentication(AuthMethod::sql_server(user, password));
    cfg.trust_cert(); // v1 : certificat auto-signé accepté (réseau interne)

    let tcp = TcpStream::connect(cfg.get_addr())
        .await
        .map_err(|e| anyhow::anyhow!("connexion SQL Server : {e}"))?;
    tcp.set_nodelay(true).ok();
    Client::connect(cfg, tcp.compat_write())
        .await
        .map_err(|e| anyhow::anyhow!("session SQL Server : {e}"))
}

pub async fn sqlserver(
    config: &Value,
    rows: Batch,
    connections: &HashMap<String, Value>,
) -> anyhow::Result<Outputs> {
    let params = resolve_connection(config, connections)?;
    let mut client = connect(&params).await?;

    let operation = params
        .get("operation")
        .and_then(Value::as_str)
        .unwrap_or("read");
    match operation {
        "read" => {
            let sql = read_sql(&params)?;
            let stream = client
                .query(&sql, &[])
                .await
                .map_err(|e| anyhow::anyhow!("requête SQL Server : {e}"))?;
            let db_rows = stream
                .into_first_result()
                .await
                .map_err(|e| anyhow::anyhow!("lecture SQL Server : {e}"))?;
            let out: Batch = db_rows.iter().map(row_to_json).collect();
            Ok(single(out))
        }
        "write" => {
            if rows.is_empty() {
                return Ok(single(rows));
            }
            let table = params
                .get("table")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow::anyhow!("operation write : config.table requis"))?;
            let ident = quote_ident_mssql(table)?;
            for row in &rows {
                let obj = row
                    .as_object()
                    .ok_or_else(|| anyhow::anyhow!("write : lignes objets attendues"))?;
                let cols: Vec<&String> = obj.keys().collect();
                if cols.is_empty() {
                    continue;
                }
                let col_idents = cols
                    .iter()
                    .map(|c| quote_ident_mssql(c))
                    .collect::<anyhow::Result<Vec<_>>>()?
                    .join(", ");
                let placeholders = (1..=cols.len())
                    .map(|i| format!("@P{i}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                let sql = format!("INSERT INTO {ident} ({col_idents}) VALUES ({placeholders})");
                let mut query = Query::new(sql);
                for c in &cols {
                    bind(&mut query, &obj[*c]);
                }
                query
                    .execute(&mut client)
                    .await
                    .map_err(|e| anyhow::anyhow!("écriture SQL Server : {e}"))?;
            }
            Ok(single(rows))
        }
        other => anyhow::bail!("connector/sqlserver : operation « {other} » (read ou write)"),
    }
}

fn read_sql(params: &Value) -> anyhow::Result<String> {
    if let Some(query) = params.get("query").and_then(Value::as_str) {
        let q = query.trim().trim_end_matches(';');
        let lower = q.to_lowercase();
        if !(lower.starts_with("select") || lower.starts_with("with")) {
            anyhow::bail!("operation read : seules les requêtes SELECT/WITH sont autorisées");
        }
        Ok(q.to_string())
    } else if let Some(table) = params.get("table").and_then(Value::as_str) {
        let ident = quote_ident_mssql(table)?;
        match params.get("limit").and_then(Value::as_u64) {
            Some(n) => Ok(format!("SELECT TOP {n} * FROM {ident}")),
            None => Ok(format!("SELECT * FROM {ident}")),
        }
    } else {
        anyhow::bail!("operation read : config.query ou config.table requis");
    }
}

/// Identifiants entre crochets `[nom]` (convention T-SQL).
fn quote_ident_mssql(raw: &str) -> anyhow::Result<String> {
    // Réutilise la validation stricte, puis re-quote façon T-SQL.
    let checked = quote_ident(raw)?; // valide les caractères / la structure
    Ok(checked
        .split('.')
        .map(|p| format!("[{}]", p.trim_matches('"')))
        .collect::<Vec<_>>()
        .join("."))
}

fn bind(query: &mut Query<'_>, value: &Value) {
    match value {
        Value::Null => query.bind(Option::<&str>::None),
        Value::Bool(b) => query.bind(*b),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                query.bind(i);
            } else {
                query.bind(n.as_f64().unwrap_or(0.0));
            }
        }
        Value::String(s) => query.bind(s.clone()),
        other => query.bind(other.to_string()),
    }
}

fn row_to_json(row: &Row) -> Value {
    let mut obj = serde_json::Map::new();
    let names: Vec<String> = row.columns().iter().map(|c| c.name().to_string()).collect();
    for (i, name) in names.into_iter().enumerate() {
        obj.insert(name, cell(row, i));
    }
    Value::Object(obj)
}

fn cell(row: &Row, i: usize) -> Value {
    if let Ok(Some(v)) = row.try_get::<i32, _>(i) {
        return json!(v);
    }
    if let Ok(Some(v)) = row.try_get::<i64, _>(i) {
        return json!(v);
    }
    if let Ok(Some(v)) = row.try_get::<f64, _>(i) {
        return json!(v);
    }
    if let Ok(Some(v)) = row.try_get::<bool, _>(i) {
        return json!(v);
    }
    if let Ok(Some(v)) = row.try_get::<&str, _>(i) {
        return Value::String(v.to_string());
    }
    Value::Null
}
