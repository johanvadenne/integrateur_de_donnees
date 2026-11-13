//! Introspection de schéma (retour test 03) : liste les objets d'une
//! connexion — tables, vues, procédures et colonnes — pour préconfigurer le
//! nœud (choix par menu au lieu de saisie manuelle). Périmètre : SQL
//! (postgresql/mysql/sqlite/sqlserver), MongoDB, et les no-code REST
//! (Airtable/Supabase/Baserow/NocoDB). Les autres types renvoient une erreur
//! « non pris en charge » → l'UI retombe sur la saisie manuelle.
//!
//! Forme du schéma renvoyé (JSON) :
//! ```json
//! { "tables":     [ { "name": "clients", "columns": [ {"name","type","nullable"} ] } ],
//!   "views":      [ { "name": "…", "columns": [ … ] } ],
//!   "procedures": [ { "name": "…" } ] }
//! ```

use std::collections::HashMap;

use serde_json::{json, Value};
use sqlx::Row;

use super::{mssql, rest, sql};

fn str_of<'a>(p: &'a Value, key: &str) -> Option<&'a str> {
    p.get(key).and_then(Value::as_str).filter(|s| !s.is_empty())
}

fn required<'a>(p: &'a Value, key: &str) -> anyhow::Result<&'a str> {
    str_of(p, key).ok_or_else(|| anyhow::anyhow!("config.{key} requis"))
}

fn column(name: impl Into<String>, dtype: impl Into<String>, nullable: bool) -> Value {
    json!({ "name": name.into(), "type": dtype.into(), "nullable": nullable })
}

/// Introspecte une connexion (params = config + credentials fusionnés).
pub async fn introspect(
    connector_type: &str,
    params: &Value,
    data_dir: &str,
) -> anyhow::Result<Value> {
    match connector_type {
        "postgresql" => postgres(params).await,
        "mysql" | "mariadb" => mysql(params).await,
        "sqlite" => sqlite(params, data_dir).await,
        "sqlserver" => sqlserver(params).await,
        "mongodb" => mongodb(params).await,
        "airtable" => airtable(params).await,
        "supabase" => supabase(params).await,
        "baserow" => baserow(params).await,
        "nocodb" => nocodb(params).await,
        other => anyhow::bail!(
            "détection automatique non disponible pour « {other} » — configuration manuelle"
        ),
    }
}

// ---------------------------------------------------------------------------
// SQL : information_schema (postgresql / mysql / sqlserver) et PRAGMA (sqlite)
// ---------------------------------------------------------------------------

/// Regroupe des lignes (table, colonne, type, nullable) en objets par table.
fn group_columns(rows: Vec<(String, Value)>) -> HashMap<String, Vec<Value>> {
    let mut map: HashMap<String, Vec<Value>> = HashMap::new();
    for (table, col) in rows {
        map.entry(table).or_default().push(col);
    }
    map
}

fn assemble(
    objects: Vec<(String, bool)>, // (nom, is_view)
    mut columns: HashMap<String, Vec<Value>>,
    procedures: Vec<String>,
) -> Value {
    let mut tables = Vec::new();
    let mut views = Vec::new();
    for (name, is_view) in objects {
        let cols = columns.remove(&name).unwrap_or_default();
        let entry = json!({ "name": name, "columns": cols });
        if is_view {
            views.push(entry);
        } else {
            tables.push(entry);
        }
    }
    json!({
        "tables": tables,
        "views": views,
        "procedures": procedures.into_iter().map(|n| json!({ "name": n })).collect::<Vec<_>>(),
    })
}

async fn postgres(params: &Value) -> anyhow::Result<Value> {
    let client = super::pg_connect(params).await?;
    const SYS: &str = "('pg_catalog', 'information_schema')";

    let objects = client
        .query(
            &format!(
                "SELECT table_name, table_type FROM information_schema.tables
                 WHERE table_schema NOT IN {SYS} ORDER BY table_name"
            ),
            &[],
        )
        .await
        .map_err(|e| anyhow::anyhow!("lecture des tables : {e}"))?
        .iter()
        .map(|r| (r.get::<_, String>(0), r.get::<_, String>(1) == "VIEW"))
        .collect();

    let col_rows = client
        .query(
            &format!(
                "SELECT table_name, column_name, data_type, is_nullable
                 FROM information_schema.columns WHERE table_schema NOT IN {SYS}
                 ORDER BY table_name, ordinal_position"
            ),
            &[],
        )
        .await
        .map_err(|e| anyhow::anyhow!("lecture des colonnes : {e}"))?
        .iter()
        .map(|r| {
            (
                r.get::<_, String>(0),
                column(r.get::<_, String>(1), r.get::<_, String>(2), r.get::<_, String>(3) == "YES"),
            )
        })
        .collect();

    let procedures = client
        .query(
            &format!(
                "SELECT routine_name FROM information_schema.routines
                 WHERE routine_schema NOT IN {SYS} ORDER BY routine_name"
            ),
            &[],
        )
        .await
        .map(|rows| rows.iter().map(|r| r.get::<_, String>(0)).collect())
        .unwrap_or_default();

    Ok(assemble(objects, group_columns(col_rows), procedures))
}

async fn mysql(params: &Value) -> anyhow::Result<Value> {
    let url = sql::mysql_url(params)?;
    let pool = sqlx::mysql::MySqlPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(std::time::Duration::from_secs(10))
        .connect(&url)
        .await
        .map_err(|e| anyhow::anyhow!("connexion MySQL : {e}"))?;

    let object_rows = sqlx::query(
        "SELECT table_name, table_type FROM information_schema.tables
         WHERE table_schema = DATABASE() ORDER BY table_name",
    )
    .fetch_all(&pool)
    .await
    .map_err(|e| anyhow::anyhow!("lecture des tables : {e}"))?;
    let objects = object_rows
        .iter()
        .map(|r| {
            let name: String = r.get(0);
            let ttype: String = r.get(1);
            (name, ttype.eq_ignore_ascii_case("VIEW"))
        })
        .collect();

    let column_rows = sqlx::query(
        "SELECT table_name, column_name, data_type, is_nullable
         FROM information_schema.columns WHERE table_schema = DATABASE()
         ORDER BY table_name, ordinal_position",
    )
    .fetch_all(&pool)
    .await
    .map_err(|e| anyhow::anyhow!("lecture des colonnes : {e}"))?;
    let cols = column_rows
        .iter()
        .map(|r| {
            let nullable: String = r.get(3);
            (
                r.get::<String, _>(0),
                column(r.get::<String, _>(1), r.get::<String, _>(2), nullable.eq_ignore_ascii_case("YES")),
            )
        })
        .collect();

    let procedures = sqlx::query(
        "SELECT routine_name FROM information_schema.routines
         WHERE routine_schema = DATABASE() ORDER BY routine_name",
    )
    .fetch_all(&pool)
    .await
    .map(|rows| rows.iter().map(|r| r.get::<String, _>(0)).collect())
    .unwrap_or_default();

    pool.close().await;
    Ok(assemble(objects, group_columns(cols), procedures))
}

async fn sqlite(params: &Value, data_dir: &str) -> anyhow::Result<Value> {
    let path = sql::sandboxed_path(params, data_dir)?;
    if !path.exists() {
        anyhow::bail!("fichier SQLite introuvable : {}", path.display());
    }
    let opts = sqlx::sqlite::SqliteConnectOptions::new().filename(&path);
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(opts)
        .await
        .map_err(|e| anyhow::anyhow!("ouverture SQLite : {e}"))?;

    let object_rows = sqlx::query(
        "SELECT name, type FROM sqlite_master WHERE type IN ('table','view')
         AND name NOT LIKE 'sqlite_%' ORDER BY name",
    )
    .fetch_all(&pool)
    .await
    .map_err(|e| anyhow::anyhow!("lecture des tables : {e}"))?;

    let mut objects = Vec::new();
    let mut columns: HashMap<String, Vec<Value>> = HashMap::new();
    for row in &object_rows {
        let name: String = row.get(0);
        let is_view: String = row.get(1);
        objects.push((name.clone(), is_view == "view"));
        // PRAGMA table_info via un identifiant validé (pas d'interpolation libre)
        let ident = super::quote_ident(&name)?;
        let info = sqlx::query(&format!("PRAGMA table_info({ident})"))
            .fetch_all(&pool)
            .await
            .unwrap_or_default();
        let cols = info
            .iter()
            .map(|r| {
                let cname: String = r.get(1);
                let ctype: String = r.get(2);
                let notnull: i64 = r.get(3);
                column(cname, ctype, notnull == 0)
            })
            .collect();
        columns.insert(name, cols);
    }
    pool.close().await;
    Ok(assemble(objects, columns, Vec::new()))
}

async fn sqlserver(params: &Value) -> anyhow::Result<Value> {
    let mut client = mssql::connect(params).await?;

    let object_rows = client
        .simple_query(
            "SELECT table_name, table_type FROM information_schema.tables ORDER BY table_name",
        )
        .await
        .map_err(|e| anyhow::anyhow!("lecture des tables : {e}"))?
        .into_first_result()
        .await
        .map_err(|e| anyhow::anyhow!("lecture SQL Server : {e}"))?;
    let objects = object_rows
        .iter()
        .map(|r| {
            let name = r.get::<&str, _>(0).unwrap_or_default().to_string();
            let ttype = r.get::<&str, _>(1).unwrap_or_default();
            (name, ttype.eq_ignore_ascii_case("VIEW"))
        })
        .collect();

    let column_rows = client
        .simple_query(
            "SELECT table_name, column_name, data_type, is_nullable
             FROM information_schema.columns ORDER BY table_name, ordinal_position",
        )
        .await
        .map_err(|e| anyhow::anyhow!("lecture des colonnes : {e}"))?
        .into_first_result()
        .await
        .map_err(|e| anyhow::anyhow!("lecture SQL Server : {e}"))?;
    let cols = column_rows
        .iter()
        .map(|r| {
            let table = r.get::<&str, _>(0).unwrap_or_default().to_string();
            let cname = r.get::<&str, _>(1).unwrap_or_default();
            let ctype = r.get::<&str, _>(2).unwrap_or_default();
            let nullable = r.get::<&str, _>(3).unwrap_or_default();
            (table, column(cname, ctype, nullable.eq_ignore_ascii_case("YES")))
        })
        .collect();

    let procedures = client
        .simple_query(
            "SELECT routine_name FROM information_schema.routines
             WHERE routine_type = 'PROCEDURE' ORDER BY routine_name",
        )
        .await
        .ok();
    let procedures = match procedures {
        Some(stream) => stream
            .into_first_result()
            .await
            .map(|rows| {
                rows.iter()
                    .map(|r| r.get::<&str, _>(0).unwrap_or_default().to_string())
                    .collect()
            })
            .unwrap_or_default(),
        None => Vec::new(),
    };

    Ok(assemble(objects, group_columns(cols), procedures))
}

// ---------------------------------------------------------------------------
// MongoDB : collections + échantillon d'un document pour les « colonnes »
// ---------------------------------------------------------------------------

async fn mongodb(params: &Value) -> anyhow::Result<Value> {
    let uri = super::mongo::mongo_uri(params);
    let client = mongodb::Client::with_uri_str(&uri)
        .await
        .map_err(|e| anyhow::anyhow!("connexion MongoDB : {e}"))?;
    let db_name = str_of(params, "database")
        .ok_or_else(|| anyhow::anyhow!("config.database requis"))?;
    let db = client.database(db_name);

    let names = db
        .list_collection_names()
        .await
        .map_err(|e| anyhow::anyhow!("liste des collections : {e}"))?;

    let mut tables = Vec::new();
    for name in names {
        // Champs déduits d'un document échantillon (schéma souple)
        let doc = db
            .collection::<mongodb::bson::Document>(&name)
            .find_one(mongodb::bson::doc! {})
            .await
            .ok()
            .flatten();
        let columns = doc
            .map(|d| {
                d.iter()
                    .map(|(k, v)| column(k, bson_type(v), true))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        tables.push(json!({ "name": name, "columns": columns }));
    }
    Ok(json!({ "tables": tables, "views": [], "procedures": [] }))
}

fn bson_type(v: &mongodb::bson::Bson) -> &'static str {
    use mongodb::bson::Bson;
    match v {
        Bson::Double(_) | Bson::Int32(_) | Bson::Int64(_) => "number",
        Bson::String(_) => "string",
        Bson::Boolean(_) => "bool",
        Bson::Array(_) => "array",
        Bson::Document(_) => "object",
        Bson::DateTime(_) => "date",
        Bson::ObjectId(_) => "objectId",
        Bson::Null => "null",
        _ => "mixed",
    }
}

// ---------------------------------------------------------------------------
// No-code REST : Airtable / Supabase / Baserow / NocoDB
// ---------------------------------------------------------------------------

fn no_procedures(tables: Vec<Value>) -> Value {
    json!({ "tables": tables, "views": [], "procedures": [] })
}

async fn airtable(params: &Value) -> anyhow::Result<Value> {
    // Le connecteur lit `base_id` ; tolère l'ancien nom `base`.
    let base = str_of(params, "base_id")
        .or_else(|| str_of(params, "base"))
        .ok_or_else(|| anyhow::anyhow!("config.base_id requis"))?;
    let key = str_of(params, "api_key")
        .or_else(|| str_of(params, "token"))
        .ok_or_else(|| anyhow::anyhow!("config.api_key requis"))?;
    let resp = rest::send(
        rest::client()?
            .get(format!("https://api.airtable.com/v0/meta/bases/{base}/tables"))
            .bearer_auth(key),
    )
    .await?;
    let tables = resp
        .get("tables")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .map(|t| {
                    let columns = t
                        .get("fields")
                        .and_then(Value::as_array)
                        .map(|fields| {
                            fields
                                .iter()
                                .map(|f| {
                                    column(
                                        f.get("name").and_then(Value::as_str).unwrap_or(""),
                                        f.get("type").and_then(Value::as_str).unwrap_or("field"),
                                        true,
                                    )
                                })
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_default();
                    json!({ "name": t.get("name").and_then(Value::as_str).unwrap_or(""), "columns": columns })
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(no_procedures(tables))
}

async fn supabase(params: &Value) -> anyhow::Result<Value> {
    // PostgREST expose le schéma OpenAPI à la racine ; les « définitions »
    // décrivent les tables et leurs colonnes.
    let base = required(params, "url")?.trim_end_matches('/');
    let key = str_of(params, "api_key")
        .or_else(|| str_of(params, "token"))
        .ok_or_else(|| anyhow::anyhow!("config.api_key requis"))?;
    let resp = rest::send(
        rest::client()?
            .get(format!("{base}/rest/v1/"))
            .header("apikey", key)
            .bearer_auth(key),
    )
    .await?;
    let defs = resp
        .get("definitions")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let tables = defs
        .into_iter()
        .map(|(name, def)| {
            let columns = def
                .get("properties")
                .and_then(Value::as_object)
                .map(|props| {
                    props
                        .iter()
                        .map(|(cname, prop)| {
                            column(
                                cname,
                                prop.get("format")
                                    .or_else(|| prop.get("type"))
                                    .and_then(Value::as_str)
                                    .unwrap_or("column"),
                                true,
                            )
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            json!({ "name": name, "columns": columns })
        })
        .collect();
    Ok(no_procedures(tables))
}

async fn baserow(params: &Value) -> anyhow::Result<Value> {
    let base = str_of(params, "url")
        .unwrap_or("https://api.baserow.io")
        .trim_end_matches('/');
    let token = required(params, "token")?;
    let db_id = params
        .get("database_id")
        .and_then(|v| v.as_i64().map(|n| n.to_string()).or_else(|| v.as_str().map(String::from)))
        .ok_or_else(|| anyhow::anyhow!("config.database_id requis"))?;
    let auth = format!("Token {token}");
    let list = rest::send(
        rest::client()?
            .get(format!("{base}/api/database/tables/database/{db_id}/"))
            .header("Authorization", &auth),
    )
    .await?;
    let mut tables = Vec::new();
    for table in list.as_array().cloned().unwrap_or_default() {
        let id = table.get("id").and_then(Value::as_i64).unwrap_or(0);
        let name = table.get("name").and_then(Value::as_str).unwrap_or("").to_string();
        let fields = rest::send(
            rest::client()?
                .get(format!("{base}/api/database/fields/table/{id}/"))
                .header("Authorization", &auth),
        )
        .await
        .unwrap_or(Value::Null);
        let columns = fields
            .as_array()
            .map(|list| {
                list.iter()
                    .map(|f| {
                        column(
                            f.get("name").and_then(Value::as_str).unwrap_or(""),
                            f.get("type").and_then(Value::as_str).unwrap_or("field"),
                            true,
                        )
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        // Baserow adresse les tables par ID numérique (config.table_id)
        tables.push(json!({ "name": name, "id": id, "columns": columns }));
    }
    Ok(no_procedures(tables))
}

async fn nocodb(params: &Value) -> anyhow::Result<Value> {
    let base = required(params, "url")?.trim_end_matches('/');
    let token = required(params, "token")?;
    let base_id = required(params, "base_id")?;
    let list = rest::send(
        rest::client()?
            .get(format!("{base}/api/v2/meta/bases/{base_id}/tables"))
            .header("xc-token", token),
    )
    .await?;
    let tables = list
        .get("list")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .map(|t| {
                    let columns = t
                        .get("columns")
                        .and_then(Value::as_array)
                        .map(|cols| {
                            cols.iter()
                                .map(|c| {
                                    column(
                                        c.get("title")
                                            .or_else(|| c.get("column_name"))
                                            .and_then(Value::as_str)
                                            .unwrap_or(""),
                                        c.get("uidt").and_then(Value::as_str).unwrap_or("column"),
                                        true,
                                    )
                                })
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_default();
                    json!({ "name": t.get("title").and_then(Value::as_str).unwrap_or(""), "columns": columns })
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(no_procedures(tables))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assemble_splits_tables_and_views() {
        let objects = vec![("clients".into(), false), ("actifs".into(), true)];
        let mut cols = HashMap::new();
        cols.insert("clients".to_string(), vec![column("id", "integer", false)]);
        let schema = assemble(objects, cols, vec!["maj_soldes".into()]);
        assert_eq!(schema["tables"].as_array().unwrap().len(), 1);
        assert_eq!(schema["tables"][0]["name"], "clients");
        assert_eq!(schema["tables"][0]["columns"][0]["name"], "id");
        assert_eq!(schema["views"].as_array().unwrap().len(), 1);
        assert_eq!(schema["procedures"][0]["name"], "maj_soldes");
    }

    #[tokio::test]
    async fn unsupported_type_is_clear() {
        let err = introspect("telegram", &json!({}), ".").await.unwrap_err();
        assert!(err.to_string().contains("non disponible"), "{err}");
    }

    /// Introspection réelle PostgreSQL (base fournie via TEST_PG_INTROSPECT_URL).
    #[tokio::test]
    async fn postgres_live_when_available() {
        let Ok(url) = std::env::var("TEST_PG_INTROSPECT_URL") else {
            eprintln!("TEST_PG_INTROSPECT_URL absente : test sauté");
            return;
        };
        let schema = introspect("postgresql", &json!({ "url": url }), ".")
            .await
            .expect("introspection");
        assert!(schema["tables"].as_array().unwrap().len() > 0, "au moins une table");
    }
}
