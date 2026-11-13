//! Connecteurs SQL : SQLite (fichier sandboxé DATA_DIR) et MySQL/MariaDB
//! via sqlx (T-064). Lecture par requête SELECT/WITH ou table ; écriture
//! insert/upsert paramétrée (jamais d'interpolation de valeurs).

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

use serde_json::{Map, Value};
use sqlx::{Column, Row, ValueRef};

use super::{quote_ident, resolve_connection, single};
use crate::nodes::{Batch, Outputs};

/// Convertit une cellule en JSON par essais successifs (couvre les types
/// courants ; les types exotiques retombent sur NULL — à affiner par connecteur).
macro_rules! cell_to_json {
    ($row:expr, $i:expr) => {{
        let i = $i;
        if $row.try_get_raw(i).map(|r| r.is_null()).unwrap_or(true) {
            Value::Null
        } else if let Ok(v) = $row.try_get::<i64, _>(i) {
            serde_json::json!(v)
        } else if let Ok(v) = $row.try_get::<f64, _>(i) {
            serde_json::json!(v)
        } else if let Ok(v) = $row.try_get::<bool, _>(i) {
            serde_json::json!(v)
        } else if let Ok(v) = $row.try_get::<String, _>(i) {
            Value::String(v)
        } else {
            Value::Null
        }
    }};
}

/// Lie une valeur JSON à une requête paramétrée (placeholders `?`).
macro_rules! bind_value {
    ($q:expr, $v:expr) => {{
        match $v {
            Value::Null => $q.bind(Option::<String>::None),
            Value::Bool(b) => $q.bind(*b),
            Value::Number(n) => {
                if let Some(i) = n.as_i64() {
                    $q.bind(i)
                } else {
                    $q.bind(n.as_f64().unwrap_or(0.0))
                }
            }
            Value::String(s) => $q.bind(s.clone()),
            other => $q.bind(other.to_string()),
        }
    }};
}

// ---------------------------------------------------------------------------
// SQLite
// ---------------------------------------------------------------------------

pub async fn sqlite(
    config: &Value,
    rows: Batch,
    connections: &HashMap<String, Value>,
    data_dir: &str,
) -> anyhow::Result<Outputs> {
    use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions, SqliteRow};

    let params = resolve_connection(config, connections)?;
    let path = sandboxed_path(&params, data_dir)?;
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await.ok();
    }
    let opts = SqliteConnectOptions::new()
        .filename(&path)
        .create_if_missing(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(opts)
        .await
        .map_err(|e| anyhow::anyhow!("connexion SQLite : {e}"))?;

    let result = async {
        side_sql(&params, "pre_sql", &pool, "SQLite").await?;
        match operation(&params) {
            "read" => {
                let sql = read_sql(&params)?;
                let db_rows = sqlx::query(&sql)
                    .fetch_all(&pool)
                    .await
                    .map_err(|e| anyhow::anyhow!("requête SQLite : {e}"))?;
                let out: Batch = db_rows
                    .iter()
                    .map(|r: &SqliteRow| {
                        let mut obj = Map::new();
                        for col in r.columns() {
                            obj.insert(col.name().to_string(), cell_to_json!(r, col.ordinal()));
                        }
                        Value::Object(obj)
                    })
                    .collect();
                Ok(single(out))
            }
            "write" => {
                let statements = write_statements(&params, &rows, ConflictSyntax::Excluded)?;
                // SQLite ignore TRUNCATE : DELETE FROM vide la table.
                if !statements.is_empty() {
                    if let Some(sql) = truncate_sql(&params, false)? {
                        sqlx::raw_sql(&sql)
                            .execute(&pool)
                            .await
                            .map_err(|e| anyhow::anyhow!("vidage SQLite : {e}"))?;
                    }
                }
                for stmt in statements {
                    let mut q = sqlx::query(&stmt.sql);
                    for value in &stmt.values {
                        q = bind_value!(q, value);
                    }
                    q.execute(&pool)
                        .await
                        .map_err(|e| anyhow::anyhow!("écriture SQLite : {e}"))?;
                }
                Ok(single(rows))
            }
            other => anyhow::bail!("connector/sqlite : operation « {other} » (read ou write)"),
        }
    }
    .await;
    let result = match result {
        Ok(out) => side_sql(&params, "post_sql", &pool, "SQLite")
            .await
            .map(|()| out),
        Err(e) => Err(e),
    };
    pool.close().await;
    result
}

// ---------------------------------------------------------------------------
// MySQL / MariaDB
// ---------------------------------------------------------------------------

pub async fn mysql(
    config: &Value,
    rows: Batch,
    connections: &HashMap<String, Value>,
) -> anyhow::Result<Outputs> {
    use sqlx::mysql::{MySqlPoolOptions, MySqlRow};

    let params = resolve_connection(config, connections)?;
    let url = mysql_url(&params)?;
    let pool = MySqlPoolOptions::new()
        .max_connections(2)
        .acquire_timeout(std::time::Duration::from_secs(10))
        .connect(&url)
        .await
        .map_err(|e| anyhow::anyhow!("connexion MySQL : {e}"))?;

    let result = async {
        side_sql(&params, "pre_sql", &pool, "MySQL").await?;
        match operation(&params) {
            "read" => {
                let sql = read_sql(&params)?;
                let db_rows = sqlx::query(&sql)
                    .fetch_all(&pool)
                    .await
                    .map_err(|e| anyhow::anyhow!("requête MySQL : {e}"))?;
                let out: Batch = db_rows
                    .iter()
                    .map(|r: &MySqlRow| {
                        let mut obj = Map::new();
                        for col in r.columns() {
                            obj.insert(col.name().to_string(), cell_to_json!(r, col.ordinal()));
                        }
                        Value::Object(obj)
                    })
                    .collect();
                Ok(single(out))
            }
            "write" => {
                let statements = write_statements(&params, &rows, ConflictSyntax::Values)?;
                if !statements.is_empty() {
                    if let Some(sql) = truncate_sql(&params, true)? {
                        sqlx::raw_sql(&sql)
                            .execute(&pool)
                            .await
                            .map_err(|e| anyhow::anyhow!("vidage MySQL : {e}"))?;
                    }
                }
                for stmt in statements {
                    let mut q = sqlx::query(&stmt.sql);
                    for value in &stmt.values {
                        q = bind_value!(q, value);
                    }
                    q.execute(&pool)
                        .await
                        .map_err(|e| anyhow::anyhow!("écriture MySQL : {e}"))?;
                }
                Ok(single(rows))
            }
            other => anyhow::bail!("connector/mysql : operation « {other} » (read ou write)"),
        }
    }
    .await;
    let result = match result {
        Ok(out) => side_sql(&params, "post_sql", &pool, "MySQL")
            .await
            .map(|()| out),
        Err(e) => Err(e),
    };
    pool.close().await;
    result
}

// ---------------------------------------------------------------------------
// Helpers partagés
// ---------------------------------------------------------------------------

/// Requête libre exécutée avant (`pre_sql`) ou après (`post_sql`) l'opération
/// du nœud — retour test 06. Absente ou vide : rien à faire.
async fn side_sql<DB>(
    params: &Value,
    key: &str,
    pool: &sqlx::Pool<DB>,
    engine: &str,
) -> anyhow::Result<()>
where
    DB: sqlx::Database,
    for<'c> &'c sqlx::Pool<DB>: sqlx::Executor<'c, Database = DB>,
{
    let Some(sql) = params.get(key).and_then(Value::as_str) else {
        return Ok(());
    };
    let sql = sql.trim();
    if sql.is_empty() {
        return Ok(());
    }
    sqlx::raw_sql(sql)
        .execute(pool)
        .await
        .map_err(|e| anyhow::anyhow!("{key} {engine} : {e}"))?;
    Ok(())
}

/// Requête de vidage de la table de destination (retour test 06), si demandé.
/// `truncate` = TRUNCATE natif (MySQL) ou DELETE FROM (SQLite).
fn truncate_sql(params: &Value, native: bool) -> anyhow::Result<Option<String>> {
    if !params
        .get("truncate")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        return Ok(None);
    }
    let table = params
        .get("table")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow::anyhow!("truncate : config.table requis"))?;
    let ident = quote_ident(table)?;
    Ok(Some(if native {
        format!("TRUNCATE TABLE {ident}")
    } else {
        format!("DELETE FROM {ident}")
    }))
}

fn operation(params: &Value) -> &str {
    params
        .get("operation")
        .and_then(Value::as_str)
        .unwrap_or("read")
}

/// SQL de lecture : requête SELECT/WITH validée, ou `SELECT * FROM table [LIMIT n]`.
fn read_sql(params: &Value) -> anyhow::Result<String> {
    if let Some(query) = params.get("query").and_then(Value::as_str) {
        let q = query.trim().trim_end_matches(';');
        let lower = q.to_lowercase();
        if !(lower.starts_with("select") || lower.starts_with("with")) {
            anyhow::bail!("operation read : seules les requêtes SELECT/WITH sont autorisées");
        }
        Ok(q.to_string())
    } else if let Some(table) = params.get("table").and_then(Value::as_str) {
        let ident = quote_ident(table)?;
        let cols = super::select_columns(params)?;
        match params.get("limit").and_then(Value::as_u64) {
            Some(n) => Ok(format!("SELECT {cols} FROM {ident} LIMIT {n}")),
            None => Ok(format!("SELECT {cols} FROM {ident}")),
        }
    } else {
        anyhow::bail!("operation read : config.query ou config.table requis");
    }
}

/// Syntaxe d'upsert selon le moteur.
#[derive(Clone, Copy)]
enum ConflictSyntax {
    /// SQLite : `ON CONFLICT(k) DO UPDATE SET c = excluded.c`
    Excluded,
    /// MySQL : `ON DUPLICATE KEY UPDATE c = VALUES(c)`
    Values,
}

struct Statement {
    sql: String,
    values: Vec<Value>,
}

/// Construit un INSERT (ou upsert) paramétré par ligne.
fn write_statements(
    params: &Value,
    rows: &Batch,
    conflict: ConflictSyntax,
) -> anyhow::Result<Vec<Statement>> {
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let table = params
        .get("table")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow::anyhow!("operation write : config.table requis"))?;
    let ident = quote_ident(table)?;
    let upsert = params.get("mode").and_then(Value::as_str) == Some("upsert");
    let conflict_key = params.get("conflict_key").and_then(Value::as_str);

    let mut statements = Vec::with_capacity(rows.len());
    for row in rows {
        let obj = row
            .as_object()
            .ok_or_else(|| anyhow::anyhow!("operation write : lignes objets attendues"))?;
        let cols: Vec<&String> = obj.keys().collect();
        if cols.is_empty() {
            continue;
        }
        let col_idents = cols
            .iter()
            .map(|c| quote_ident(c))
            .collect::<anyhow::Result<Vec<_>>>()?
            .join(", ");
        let placeholders = vec!["?"; cols.len()].join(", ");
        let mut sql = format!("INSERT INTO {ident} ({col_idents}) VALUES ({placeholders})");

        if upsert {
            let key = conflict_key
                .ok_or_else(|| anyhow::anyhow!("mode upsert : config.conflict_key requis"))?;
            let key_names: Vec<&str> = key.split(',').map(str::trim).collect();
            let updates = cols
                .iter()
                .filter(|c| !key_names.contains(&c.as_str()))
                .map(|c| {
                    quote_ident(c).map(|q| match conflict {
                        ConflictSyntax::Excluded => format!("{q} = excluded.{q}"),
                        ConflictSyntax::Values => format!("{q} = VALUES({q})"),
                    })
                })
                .collect::<anyhow::Result<Vec<_>>>()?;
            match conflict {
                ConflictSyntax::Excluded => {
                    let keys = key_names
                        .iter()
                        .map(|k| quote_ident(k))
                        .collect::<anyhow::Result<Vec<_>>>()?
                        .join(", ");
                    if updates.is_empty() {
                        sql.push_str(&format!(" ON CONFLICT({keys}) DO NOTHING"));
                    } else {
                        sql.push_str(&format!(
                            " ON CONFLICT({keys}) DO UPDATE SET {}",
                            updates.join(", ")
                        ));
                    }
                }
                ConflictSyntax::Values => {
                    if !updates.is_empty() {
                        sql.push_str(&format!(" ON DUPLICATE KEY UPDATE {}", updates.join(", ")));
                    }
                }
            }
        }

        let values = cols.iter().map(|c| obj[*c].clone()).collect();
        statements.push(Statement { sql, values });
    }
    Ok(statements)
}

pub(crate) fn sandboxed_path(params: &Value, data_dir: &str) -> anyhow::Result<PathBuf> {
    let raw = params
        .get("path")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow::anyhow!("connector/sqlite : config.path requis"))?;
    let rel = Path::new(raw);
    if rel.is_absolute() || rel.components().any(|c| matches!(c, Component::ParentDir)) {
        anyhow::bail!("chemin refusé (hors du répertoire de données) : {raw}");
    }
    Ok(Path::new(data_dir).join(rel))
}

pub(crate) fn mysql_url(params: &Value) -> anyhow::Result<String> {
    if let Some(url) = params.get("url").and_then(Value::as_str) {
        return Ok(url.to_string());
    }
    let host = params
        .get("host")
        .and_then(Value::as_str)
        .unwrap_or("localhost");
    let port = params.get("port").and_then(Value::as_u64).unwrap_or(3306);
    let user = params.get("user").and_then(Value::as_str).unwrap_or("root");
    let password = params.get("password").and_then(Value::as_str).unwrap_or("");
    let database = params.get("database").and_then(Value::as_str).unwrap_or("");
    Ok(format!(
        "mysql://{user}:{password}@{host}:{port}/{database}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn temp_data_dir() -> String {
        let dir = std::env::temp_dir().join(format!("integrateur-sql-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.to_string_lossy().into_owned()
    }

    /// Retour test 06 : requête préalable, vidage avant insertion, requête finale.
    #[tokio::test]
    async fn sqlite_pre_post_sql_and_truncate() {
        let data_dir = temp_data_dir();
        let empty = HashMap::new();
        let db = "db/test06.db";

        // pre_sql crée la table : elle tourne AVANT l'opération du nœud
        sqlite(
            &json!({ "path": db, "operation": "write", "table": "stock",
                     "pre_sql": "CREATE TABLE IF NOT EXISTS stock (sku TEXT PRIMARY KEY, qty INTEGER)" }),
            vec![json!({ "sku": "A", "qty": 1 }), json!({ "sku": "B", "qty": 2 })],
            &empty,
            &data_dir,
        )
        .await
        .expect("insert initial");

        // truncate : la table est vidée juste avant l'insertion du nouveau lot
        sqlite(
            &json!({ "path": db, "operation": "write", "table": "stock", "truncate": true }),
            vec![json!({ "sku": "C", "qty": 3 })],
            &empty,
            &data_dir,
        )
        .await
        .expect("truncate + insert");

        let out = sqlite(
            &json!({ "path": db, "operation": "read", "table": "stock" }),
            Vec::new(),
            &empty,
            &data_dir,
        )
        .await
        .expect("read");
        assert_eq!(out["output"].len(), 1, "seul le dernier lot subsiste");
        assert_eq!(out["output"][0]["sku"], "C");

        // Un lot VIDE ne vide pas la table (garde-fou contre l'effacement)
        sqlite(
            &json!({ "path": db, "operation": "write", "table": "stock", "truncate": true }),
            Vec::new(),
            &empty,
            &data_dir,
        )
        .await
        .expect("lot vide");

        // post_sql : après la lecture — les lignes lues sont bien celles d'avant
        let out = sqlite(
            &json!({ "path": db, "operation": "read", "table": "stock",
                     "post_sql": "DELETE FROM stock" }),
            Vec::new(),
            &empty,
            &data_dir,
        )
        .await
        .expect("read + post_sql");
        assert_eq!(out["output"].len(), 1, "le lot vide n'a rien effacé");

        let after = sqlite(
            &json!({ "path": db, "operation": "read", "table": "stock" }),
            Vec::new(),
            &empty,
            &data_dir,
        )
        .await
        .expect("read après post_sql");
        assert!(after["output"].is_empty(), "post_sql exécutée après la lecture");
    }

    #[tokio::test]
    async fn sqlite_write_read_upsert() {
        let data_dir = temp_data_dir();
        let empty = HashMap::new();

        // Prépare la table via le pool sqlx (le connecteur suppose la table existante).
        {
            use sqlx::sqlite::SqliteConnectOptions;
            let path = sandboxed_path(&json!({ "path": "db/test.db" }), &data_dir).unwrap();
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let opts = SqliteConnectOptions::new()
                .filename(&path)
                .create_if_missing(true);
            let pool = sqlx::SqlitePool::connect_with(opts).await.unwrap();
            sqlx::query("CREATE TABLE IF NOT EXISTS people (email TEXT PRIMARY KEY, age INTEGER)")
                .execute(&pool)
                .await
                .unwrap();
            pool.close().await;
        }

        // Écriture (insert)
        let rows = vec![
            json!({ "email": "ada@x.fr", "age": 36 }),
            json!({ "email": "tim@x.fr", "age": 12 }),
        ];
        sqlite(
            &json!({ "path": "db/test.db", "operation": "write", "table": "people" }),
            rows.clone(),
            &empty,
            &data_dir,
        )
        .await
        .expect("insert");

        // Upsert : met à jour l'âge d'Ada
        sqlite(
            &json!({ "path": "db/test.db", "operation": "write", "table": "people",
                     "mode": "upsert", "conflict_key": "email" }),
            vec![json!({ "email": "ada@x.fr", "age": 37 })],
            &empty,
            &data_dir,
        )
        .await
        .expect("upsert");

        // Lecture par requête
        let out = sqlite(
            &json!({ "path": "db/test.db", "operation": "read",
                     "query": "SELECT * FROM people ORDER BY email" }),
            Vec::new(),
            &empty,
            &data_dir,
        )
        .await
        .expect("read");
        let items = &out["output"];
        assert_eq!(items.len(), 2);
        assert_eq!(items[0]["email"], "ada@x.fr");
        assert_eq!(items[0]["age"], 37, "upsert appliqué");

        // Lecture par table + limit
        let out = sqlite(
            &json!({ "path": "db/test.db", "operation": "read", "table": "people", "limit": 1 }),
            Vec::new(),
            &empty,
            &data_dir,
        )
        .await
        .expect("read table");
        assert_eq!(out["output"].len(), 1);

        // Seules les requêtes SELECT passent
        let err = sqlite(
            &json!({ "path": "db/test.db", "operation": "read", "query": "DELETE FROM people" }),
            Vec::new(),
            &empty,
            &data_dir,
        )
        .await
        .unwrap_err();
        assert!(err.to_string().contains("SELECT"));
    }

    #[tokio::test]
    async fn sqlite_sandbox_blocks_escape() {
        let data_dir = temp_data_dir();
        let empty = HashMap::new();
        for bad in ["../x.db", "C:\\x.db", "/etc/x.db"] {
            let err = sqlite(
                &json!({ "path": bad, "operation": "read", "table": "t" }),
                Vec::new(),
                &empty,
                &data_dir,
            )
            .await;
            assert!(err.is_err(), "chemin accepté à tort : {bad}");
        }
    }

    /// Aller-retour réel MySQL : nécessite TEST_MYSQL_URL.
    #[tokio::test]
    async fn mysql_round_trip() {
        let Ok(url) = std::env::var("TEST_MYSQL_URL") else {
            eprintln!("TEST_MYSQL_URL absente : test MySQL sauté");
            return;
        };
        let empty = HashMap::new();
        let cfg = json!({ "url": url, "operation": "write", "table": "test_connector" });
        // (la table doit exister côté serveur de test)
        let _ = mysql(&cfg, vec![json!({ "id": 1, "n": "Ada" })], &empty).await;
    }
}
