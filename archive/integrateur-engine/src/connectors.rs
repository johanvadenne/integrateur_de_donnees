//! Connecteurs sources/destinations (T-061/T-062/T-063/T-067).
//!
//! Fichiers locaux (CSV/JSON/JSONL, confinés à DATA_DIR), HTTP REST,
//! PostgreSQL. Les connexions du workspace (`connection_id`) sont résolues
//! par l'API (credentials déchiffrés) et injectées dans ExecuteRequest ;
//! la config inline reste possible ({{env.*}} pour les secrets).

pub mod ftp;
pub mod google;
pub mod introspect;
pub mod mail;
pub mod microsoft;
pub mod mongo;
pub mod mssql;
pub mod redis;
pub mod rest;
pub mod sftp;
pub mod sql;
pub mod test;
pub mod watch;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use crate::nodes::{Batch, Outputs};
use crate::parsers;

pub(crate) fn single(rows: Batch) -> Outputs {
    HashMap::from([("output".to_string(), rows)])
}

/// Fusionne la connexion référencée dans la config du nœud :
/// connexion.config < connexion.credentials < config du nœud (qui surcharge).
pub fn resolve_connection(
    config: &Value,
    connections: &HashMap<String, Value>,
) -> anyhow::Result<Value> {
    let Some(id) = config.get("connection_id").and_then(Value::as_str) else {
        return Ok(config.clone());
    };
    let connection = connections.get(id).ok_or_else(|| {
        anyhow::anyhow!("connexion {id} inconnue (non injectée par l'API — droits ou workspace ?)")
    })?;
    let mut merged = Map::new();
    if let Some(o) = connection.get("config").and_then(Value::as_object) {
        merged.extend(o.clone());
    }
    if let Some(o) = connection.get("credentials").and_then(Value::as_object) {
        merged.extend(o.clone());
    }
    if let Some(o) = config.as_object() {
        merged.extend(o.clone());
    }
    Ok(Value::Object(merged))
}

// ---------------------------------------------------------------------------
// Fichiers (T-067)
// ---------------------------------------------------------------------------

/// `connector/file_read` : lit un fichier de DATA_DIR.
/// Config : `{ "path": "in/clients.csv", "format": "csv|json|jsonl",
///             "delimiter": ";", "headers": true }`
pub async fn file_read(config: &Value, data_dir: &str) -> anyhow::Result<Outputs> {
    let path = resolve_sandboxed(config, data_dir)?;
    let format = detect_format(config, &path)?;
    let bytes = tokio::fs::read(&path)
        .await
        .map_err(|e| anyhow::anyhow!("lecture de {} : {e}", path.display()))?;

    let rows = match format.as_str() {
        "csv" => {
            let delimiter = config
                .get("delimiter")
                .and_then(Value::as_str)
                .and_then(|s| s.bytes().next())
                .unwrap_or(b',');
            let headers = config
                .get("headers")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            parsers::parse_csv(&bytes, delimiter, headers)?
        }
        "json" => {
            let parsed: Value = serde_json::from_slice(&bytes)
                .map_err(|e| anyhow::anyhow!("JSON invalide : {e}"))?;
            match parsed {
                Value::Array(items) => items,
                other => vec![other],
            }
        }
        "jsonl" => String::from_utf8_lossy(&bytes)
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| {
                serde_json::from_str(l).map_err(|e| anyhow::anyhow!("ligne JSONL invalide : {e}"))
            })
            .collect::<anyhow::Result<Vec<_>>>()?,
        "xlsx" | "xls" | "ods" => read_excel(&bytes, config)?,
        other => anyhow::bail!("format inconnu : {other} (csv, json, jsonl ou xlsx)"),
    };
    Ok(single(rows))
}

/// Lecture Excel/ODS via calamine (T-060).
/// Config additionnelle : `{ "sheet": "Feuille1", "headers": true }`
fn read_excel(bytes: &[u8], config: &Value) -> anyhow::Result<Batch> {
    use calamine::Reader;

    let cursor = std::io::Cursor::new(bytes.to_vec());
    let mut workbook = calamine::open_workbook_auto_from_rs(cursor)
        .map_err(|e| anyhow::anyhow!("classeur illisible : {e}"))?;
    let sheet = match config.get("sheet").and_then(Value::as_str) {
        Some(name) => name.to_string(),
        None => workbook
            .sheet_names()
            .first()
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("classeur sans feuille"))?,
    };
    let range = workbook
        .worksheet_range(&sheet)
        .map_err(|e| anyhow::anyhow!("feuille « {sheet} » illisible : {e}"))?;

    let headers = config
        .get("headers")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let mut rows_iter = range.rows();
    let columns: Vec<String> = if headers {
        rows_iter
            .next()
            .map(|r| {
                r.iter()
                    .enumerate()
                    .map(|(i, cell)| {
                        let name = excel_cell_to_json(cell);
                        match name.as_str() {
                            Some(s) if !s.trim().is_empty() => s.trim().to_string(),
                            _ => format!("col_{i}"),
                        }
                    })
                    .collect()
            })
            .unwrap_or_default()
    } else {
        Vec::new()
    };

    let mut out = Vec::new();
    for row in rows_iter {
        let mut obj = Map::new();
        for (i, cell) in row.iter().enumerate() {
            let key = columns
                .get(i)
                .cloned()
                .unwrap_or_else(|| format!("col_{i}"));
            obj.insert(key, excel_cell_to_json(cell));
        }
        out.push(Value::Object(obj));
    }
    Ok(out)
}

fn excel_cell_to_json(cell: &calamine::Data) -> Value {
    use calamine::Data;
    match cell {
        Data::Empty => Value::Null,
        Data::String(s) => Value::String(s.clone()),
        Data::Float(f) => json!(f),
        Data::Int(i) => json!(i),
        Data::Bool(b) => Value::Bool(*b),
        Data::DateTime(dt) => dt
            .as_datetime()
            .map(|d| json!(d.to_string()))
            .unwrap_or_else(|| json!(dt.as_f64())),
        Data::DateTimeIso(s) | Data::DurationIso(s) => Value::String(s.clone()),
        Data::Error(e) => Value::String(format!("#ERREUR {e:?}")),
    }
}

/// `connector/file_write` : écrit les lignes reçues dans DATA_DIR.
/// Config : `{ "path": "out/resultat.json", "format": "csv|json|jsonl",
///             "mode": "overwrite|append", "delimiter": ";" }`
/// Sortie : les lignes passent telles quelles (chaînage possible).
pub async fn file_write(config: &Value, data_dir: &str, rows: Batch) -> anyhow::Result<Outputs> {
    let path = resolve_sandboxed(config, data_dir)?;
    let format = detect_format(config, &path)?;
    let append = config.get("mode").and_then(Value::as_str) == Some("append");

    // Excel : format binaire, écrit directement par la bibliothèque
    if format == "xlsx" {
        if append {
            anyhow::bail!("mode append non supporté pour xlsx");
        }
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent).await.ok();
        }
        write_excel(&path, &rows)?;
        return Ok(single(rows));
    }

    let content = match format.as_str() {
        "csv" => {
            let delimiter = config
                .get("delimiter")
                .and_then(Value::as_str)
                .and_then(|s| s.bytes().next())
                .unwrap_or(b',');
            parsers::write_csv(&rows, delimiter)?
        }
        "json" => serde_json::to_string_pretty(&Value::Array(rows.clone()))?,
        "jsonl" => {
            let mut s = String::new();
            for row in &rows {
                s.push_str(&row.to_string());
                s.push('\n');
            }
            s
        }
        other => anyhow::bail!("format inconnu : {other} (csv, json ou jsonl)"),
    };

    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await.ok();
    }
    if append {
        let mut existing = tokio::fs::read_to_string(&path).await.unwrap_or_default();
        existing.push_str(&content);
        tokio::fs::write(&path, existing).await
    } else {
        tokio::fs::write(&path, content).await
    }
    .map_err(|e| anyhow::anyhow!("écriture de {} : {e}", path.display()))?;

    Ok(single(rows))
}

/// Résout `config.path` en le confinant à DATA_DIR (pas de traversée `..`,
/// pas de chemin absolu) — sandbox fichiers (T-040).
fn resolve_sandboxed(config: &Value, data_dir: &str) -> anyhow::Result<PathBuf> {
    let raw = config
        .get("path")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow::anyhow!("config.path requis"))?;
    let relative = Path::new(raw);
    if relative.is_absolute()
        || relative
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        anyhow::bail!("chemin refusé (hors du répertoire de données) : {raw}");
    }
    Ok(Path::new(data_dir).join(relative))
}

/// Écriture Excel via rust_xlsxwriter (T-060). Colonnes = union des clés.
fn write_excel(path: &Path, rows: &Batch) -> anyhow::Result<()> {
    let mut columns: Vec<String> = Vec::new();
    for row in rows {
        if let Some(obj) = row.as_object() {
            for key in obj.keys() {
                if !columns.contains(key) {
                    columns.push(key.clone());
                }
            }
        }
    }

    let mut workbook = rust_xlsxwriter::Workbook::new();
    let worksheet = workbook.add_worksheet();
    for (c, name) in columns.iter().enumerate() {
        worksheet.write(0, c as u16, name)?;
    }
    for (r, row) in rows.iter().enumerate() {
        let r = (r + 1) as u32;
        for (c, name) in columns.iter().enumerate() {
            let c = c as u16;
            match row.get(name) {
                None | Some(Value::Null) => {}
                Some(Value::String(s)) => {
                    worksheet.write(r, c, s)?;
                }
                Some(Value::Number(n)) => {
                    worksheet.write(r, c, n.as_f64().unwrap_or_default())?;
                }
                Some(Value::Bool(b)) => {
                    worksheet.write(r, c, *b)?;
                }
                Some(other) => {
                    worksheet.write(r, c, other.to_string())?;
                }
            }
        }
    }
    workbook.save(path)?;
    Ok(())
}

fn detect_format(config: &Value, path: &Path) -> anyhow::Result<String> {
    if let Some(f) = config.get("format").and_then(Value::as_str) {
        return Ok(f.to_lowercase());
    }
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase())
        .ok_or_else(|| anyhow::anyhow!("format indéterminable : préciser config.format"))
}

// ---------------------------------------------------------------------------
// (Dé)sérialisation réutilisable (fichiers distants FTP/SFTP)
// ---------------------------------------------------------------------------

/// Format effectif : `config.format`, sinon l'extension de `name`.
pub(crate) fn format_of(config: &Value, name: &str) -> anyhow::Result<String> {
    detect_format(config, Path::new(name))
}

/// Octets → lignes selon le format (csv, json, jsonl, xlsx).
pub(crate) fn decode_rows(config: &Value, bytes: &[u8], name: &str) -> anyhow::Result<Batch> {
    match format_of(config, name)?.as_str() {
        "csv" => {
            let delimiter = config
                .get("delimiter")
                .and_then(Value::as_str)
                .and_then(|s| s.bytes().next())
                .unwrap_or(b',');
            let headers = config
                .get("headers")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            parsers::parse_csv(bytes, delimiter, headers)
        }
        "json" => match serde_json::from_slice(bytes)? {
            Value::Array(items) => Ok(items),
            other => Ok(vec![other]),
        },
        "jsonl" => String::from_utf8_lossy(bytes)
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| serde_json::from_str(l).map_err(|e| anyhow::anyhow!("ligne JSONL : {e}")))
            .collect(),
        "xlsx" | "xls" | "ods" => read_excel(bytes, config),
        other => anyhow::bail!("format inconnu : {other} (csv, json, jsonl ou xlsx)"),
    }
}

/// Lignes → octets selon le format.
pub(crate) fn encode_rows(config: &Value, rows: &Batch, name: &str) -> anyhow::Result<Vec<u8>> {
    match format_of(config, name)?.as_str() {
        "csv" => {
            let delimiter = config
                .get("delimiter")
                .and_then(Value::as_str)
                .and_then(|s| s.bytes().next())
                .unwrap_or(b',');
            Ok(parsers::write_csv(rows, delimiter)?.into_bytes())
        }
        "json" => Ok(serde_json::to_string_pretty(&Value::Array(rows.clone()))?.into_bytes()),
        "jsonl" => {
            let mut s = String::new();
            for row in rows {
                s.push_str(&row.to_string());
                s.push('\n');
            }
            Ok(s.into_bytes())
        }
        "xlsx" => write_excel_bytes(rows),
        other => anyhow::bail!("format inconnu : {other} (csv, json, jsonl ou xlsx)"),
    }
}

/// Comme `write_excel` mais vers un tampon mémoire (pour l'envoi distant).
fn write_excel_bytes(rows: &Batch) -> anyhow::Result<Vec<u8>> {
    let mut columns: Vec<String> = Vec::new();
    for row in rows {
        if let Some(obj) = row.as_object() {
            for key in obj.keys() {
                if !columns.contains(key) {
                    columns.push(key.clone());
                }
            }
        }
    }
    let mut workbook = rust_xlsxwriter::Workbook::new();
    let worksheet = workbook.add_worksheet();
    for (c, name) in columns.iter().enumerate() {
        worksheet.write(0, c as u16, name)?;
    }
    for (r, row) in rows.iter().enumerate() {
        let r = (r + 1) as u32;
        for (c, name) in columns.iter().enumerate() {
            match row.get(name) {
                None | Some(Value::Null) => {}
                Some(Value::String(s)) => {
                    worksheet.write(r, c as u16, s)?;
                }
                Some(Value::Number(n)) => {
                    worksheet.write(r, c as u16, n.as_f64().unwrap_or_default())?;
                }
                Some(Value::Bool(b)) => {
                    worksheet.write(r, c as u16, *b)?;
                }
                Some(other) => {
                    worksheet.write(r, c as u16, other.to_string())?;
                }
            }
        }
    }
    Ok(workbook.save_to_buffer()?)
}

// ---------------------------------------------------------------------------
// HTTP REST (T-062, v1)
// ---------------------------------------------------------------------------

/// `connector/http_request` : requête HTTP, réponse JSON → lignes.
/// Config : `{ "url": "https://…", "method": "GET", "headers": { … },
///             "body": { … }, "timeout_s": 30,
///             "auth": { "type": "bearer", "token": "{{env.API_TOKEN}}" } }`
/// Auth : bearer | basic {username,password} | api_key {header, value}.
/// Pagination automatique et rate limiting : itération suivante de T-062.
pub async fn http_request(config: &Value) -> anyhow::Result<Outputs> {
    let url = config
        .get("url")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow::anyhow!("connector/http_request : config.url requise"))?;
    crate::ssrf::validate_outbound_url(url)?;
    let method = config
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or("GET")
        .to_uppercase();
    let timeout = config
        .get("timeout_s")
        .and_then(Value::as_u64)
        .unwrap_or(30)
        .min(300);

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(timeout))
        .build()
        .map_err(|e| anyhow::anyhow!("client HTTP : {e}"))?;

    let mut request = match method.as_str() {
        "GET" => client.get(url),
        "POST" => client.post(url),
        "PUT" => client.put(url),
        "PATCH" => client.patch(url),
        "DELETE" => client.delete(url),
        other => anyhow::bail!("méthode HTTP non supportée : {other}"),
    };

    if let Some(headers) = config.get("headers").and_then(Value::as_object) {
        for (k, v) in headers {
            if let Some(v) = v.as_str() {
                request = request.header(k, v);
            }
        }
    }
    if let Some(auth) = config.get("auth").and_then(Value::as_object) {
        request = match auth.get("type").and_then(Value::as_str) {
            Some("bearer") => {
                let token = auth
                    .get("token")
                    .and_then(Value::as_str)
                    .ok_or_else(|| anyhow::anyhow!("auth bearer : token requis"))?;
                request.bearer_auth(token)
            }
            Some("basic") => {
                let user = auth.get("username").and_then(Value::as_str).unwrap_or("");
                let password = auth.get("password").and_then(Value::as_str);
                request.basic_auth(user, password)
            }
            Some("api_key") => {
                let header = auth
                    .get("header")
                    .and_then(Value::as_str)
                    .unwrap_or("X-API-Key");
                let value = auth
                    .get("value")
                    .and_then(Value::as_str)
                    .ok_or_else(|| anyhow::anyhow!("auth api_key : value requise"))?;
                request.header(header, value)
            }
            Some(other) => anyhow::bail!("type d'auth inconnu : {other}"),
            None => request,
        };
    }
    if let Some(body) = config.get("body") {
        if !body.is_null() {
            request = request.json(body);
        }
    }

    let response = request
        .send()
        .await
        .map_err(|e| anyhow::anyhow!("requête HTTP : {e}"))?;
    let status = response.status();
    let text = response
        .text()
        .await
        .map_err(|e| anyhow::anyhow!("lecture de la réponse : {e}"))?;

    if !status.is_success() {
        anyhow::bail!(
            "HTTP {status} : {}",
            text.chars().take(300).collect::<String>()
        );
    }

    let rows = match serde_json::from_str::<Value>(&text) {
        Ok(Value::Array(items)) => items,
        Ok(other) => vec![other],
        Err(_) => vec![json!({ "raw": text, "status": status.as_u16() })],
    };
    Ok(single(rows))
}

// ---------------------------------------------------------------------------
// PostgreSQL (T-063)
// ---------------------------------------------------------------------------

/// `connector/postgresql` : lecture/écriture PostgreSQL.
/// Config (fusionnée avec la connexion référencée par `connection_id`) :
/// - connexion : `{ "host", "port", "database", "user", "password" }` ou `{ "url": "postgresql://…" }`
/// - lecture  : `{ "operation": "read", "query": "SELECT …" }` ou `{ "operation": "read", "table": "clients", "limit": 1000 }`
/// - écriture : `{ "operation": "write", "table": "clients", "mode": "insert|upsert", "conflict_key": "email" }`
/// - autour   : `{ "pre_sql": "…", "post_sql": "…", "truncate": true }` (retour test 06)
///
/// Le mapping de types est délégué à PostgreSQL : lecture via `row_to_json`,
/// écriture via `jsonb_populate_recordset` (les colonnes absentes des lignes
/// reçoivent leur valeur par défaut / NULL).
pub async fn postgresql(
    config: &Value,
    rows: Batch,
    connections: &HashMap<String, Value>,
) -> anyhow::Result<Outputs> {
    let params = resolve_connection(config, connections)?;
    let client = pg_connect(&params).await?;
    let has = |key: &str| {
        params
            .get(key)
            .and_then(Value::as_str)
            .is_some_and(|s| !s.trim().is_empty())
    };
    // Requête préalable (retour test 06), puis l'opération, puis la requête
    // finale — toutes deux facultatives et exécutées une fois par nœud.
    pg_side_sql(&client, &params, "pre_sql").await?;
    let outputs = match params
        .get("operation")
        .and_then(Value::as_str)
        .unwrap_or("read")
    {
        "read" => pg_read(&client, &params).await,
        // Écriture (retour test 03) : table (défaut), procédure ou requête libre
        "write" if has("procedure") => pg_call_procedure(&client, &params, rows).await,
        "write" if has("statement") => pg_exec_statement(&client, &params, rows).await,
        "write" => pg_write(&client, &params, rows).await,
        other => {
            anyhow::bail!("connector/postgresql : operation inconnue « {other} » (read ou write)")
        }
    }?;
    pg_side_sql(&client, &params, "post_sql").await?;
    Ok(outputs)
}

/// Requête libre exécutée avant (`pre_sql`) ou après (`post_sql`) l'opération
/// du nœud — retour test 06. Absente ou vide : rien à faire.
async fn pg_side_sql(
    client: &tokio_postgres::Client,
    params: &Value,
    key: &str,
) -> anyhow::Result<()> {
    let Some(sql) = params.get(key).and_then(Value::as_str) else {
        return Ok(());
    };
    if sql.trim().is_empty() {
        return Ok(());
    }
    client
        .batch_execute(sql)
        .await
        .map_err(|e| pg_error(&format!("{key} PostgreSQL"), &e))?;
    tracing::debug!("PostgreSQL : {key} exécutée");
    Ok(())
}

/// CALL d'une procédure stockée, une fois par ligne d'entrée. Les arguments
/// (`config.proc_args` : `[{ "from": "field"|"const", "value": … }]`) sont
/// rendus en littéraux quotés — PostgreSQL coerce les littéraux « unknown »
/// vers les types déclarés de la procédure.
async fn pg_call_procedure(
    client: &tokio_postgres::Client,
    params: &Value,
    rows: Batch,
) -> anyhow::Result<Outputs> {
    let name = params
        .get("procedure")
        .and_then(Value::as_str)
        .expect("garanti par le dispatch");
    let ident = quote_ident(name)?;
    let args: Vec<Value> = params
        .get("proc_args")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    for row in &rows {
        let literals = args
            .iter()
            .map(|arg| write_arg_literal(arg, row))
            .collect::<anyhow::Result<Vec<_>>>()?;
        let sql = format!("CALL {ident}({})", literals.join(", "));
        client
            .batch_execute(&sql)
            .await
            .map_err(|e| pg_error(&format!("CALL {name}"), &e))?;
    }
    tracing::debug!("PostgreSQL : procédure {name} appelée {} fois", rows.len());
    Ok(single(rows))
}

/// Requête d'écriture libre, exécutée une seule fois pour le lot (les lignes
/// traversent le nœud inchangées).
async fn pg_exec_statement(
    client: &tokio_postgres::Client,
    params: &Value,
    rows: Batch,
) -> anyhow::Result<Outputs> {
    let statement = params
        .get("statement")
        .and_then(Value::as_str)
        .expect("garanti par le dispatch");
    client
        .batch_execute(statement)
        .await
        .map_err(|e| pg_error("requête d'écriture PostgreSQL", &e))?;
    Ok(single(rows))
}

/// Résout un argument de procédure (`{from, value}`) pour une ligne donnée et
/// le rend en littéral SQL sûr (chaînes quotées, quotes doublées).
fn write_arg_literal(arg: &Value, row: &Value) -> anyhow::Result<String> {
    let from = arg.get("from").and_then(Value::as_str).unwrap_or("const");
    let resolved = if from == "field" {
        let key = arg
            .get("value")
            .and_then(Value::as_str)
            .ok_or_else(|| anyhow::anyhow!("proc_args : value (nom de champ) requis"))?;
        row.get(key).cloned().unwrap_or(Value::Null)
    } else {
        arg.get("value").cloned().unwrap_or(Value::Null)
    };
    Ok(sql_literal(&resolved))
}

/// Littéral SQL d'une valeur JSON : NULL / bool / nombre bruts, le reste en
/// chaîne quotée (objets et tableaux sérialisés en JSON).
fn sql_literal(value: &Value) -> String {
    match value {
        Value::Null => "NULL".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => format!("'{}'", s.replace('\'', "''")),
        other => format!("'{}'", other.to_string().replace('\'', "''")),
    }
}

/// Message d'erreur PostgreSQL exploitable (retour test) : le `Display` de
/// tokio_postgres se résume à « db error », tout le contexte utile vit dans le
/// `DbError` renvoyé par le serveur. On en extrait le message, le détail,
/// l'indice, l'objet visé (table.colonne, contrainte) et le SQLSTATE.
pub(crate) fn pg_error(context: &str, error: &tokio_postgres::Error) -> anyhow::Error {
    let Some(db) = error.as_db_error() else {
        return anyhow::anyhow!("{context} : {error}");
    };
    let mut message = db.message().to_string();
    if let Some(detail) = db.detail() {
        message.push_str(" — ");
        message.push_str(detail);
    }
    if let Some(hint) = db.hint() {
        message.push_str(" — piste : ");
        message.push_str(hint);
    }

    // Objet visé : « table.colonne », contrainte, puis code SQLSTATE.
    let mut markers: Vec<String> = Vec::new();
    match (db.table(), db.column()) {
        (Some(table), Some(column)) => markers.push(format!("{table}.{column}")),
        (Some(table), None) => markers.push(table.to_string()),
        (None, Some(column)) => markers.push(format!("colonne {column}")),
        (None, None) => {}
    }
    if let Some(constraint) = db.constraint() {
        markers.push(format!("contrainte {constraint}"));
    }
    markers.push(format!("SQLSTATE {}", db.code().code()));

    anyhow::anyhow!("{context} : {message} [{}]", markers.join(", "))
}

pub(crate) async fn pg_connect(params: &Value) -> anyhow::Result<tokio_postgres::Client> {
    let mut cfg = if let Some(url) = params.get("url").and_then(Value::as_str) {
        url.parse::<tokio_postgres::Config>()
            .map_err(|e| anyhow::anyhow!("URL PostgreSQL invalide : {e}"))?
    } else {
        let mut c = tokio_postgres::Config::new();
        c.host(
            params
                .get("host")
                .and_then(Value::as_str)
                .unwrap_or("localhost"),
        );
        c.port(params.get("port").and_then(Value::as_u64).unwrap_or(5432) as u16);
        if let Some(db) = params.get("database").and_then(Value::as_str) {
            c.dbname(db);
        }
        if let Some(user) = params.get("user").and_then(Value::as_str) {
            c.user(user);
        }
        if let Some(password) = params.get("password").and_then(Value::as_str) {
            c.password(password);
        }
        c
    };
    cfg.connect_timeout(std::time::Duration::from_secs(10));

    // TLS : NoTls en v1 (réseau interne) — rustls prévu avec l'option SSL de la spec
    let (client, connection) = cfg
        .connect(tokio_postgres::NoTls)
        .await
        .map_err(|e| pg_error("connexion PostgreSQL", &e))?;
    tokio::spawn(async move {
        if let Err(e) = connection.await {
            tracing::warn!("connexion PostgreSQL fermée : {e}");
        }
    });
    Ok(client)
}

async fn pg_read(client: &tokio_postgres::Client, params: &Value) -> anyhow::Result<Outputs> {
    let inner = if let Some(query) = params.get("query").and_then(Value::as_str) {
        let query = query.trim().trim_end_matches(';');
        let lower = query.to_lowercase();
        if !(lower.starts_with("select") || lower.starts_with("with")) {
            anyhow::bail!("operation read : seules les requêtes SELECT/WITH sont autorisées");
        }
        query.to_string()
    } else if let Some(table) = params.get("table").and_then(Value::as_str) {
        let ident = quote_ident(table)?;
        let cols = select_columns(params)?;
        match params.get("limit").and_then(Value::as_u64) {
            Some(n) => format!("SELECT {cols} FROM {ident} LIMIT {n}"),
            None => format!("SELECT {cols} FROM {ident}"),
        }
    } else {
        anyhow::bail!("operation read : config.query ou config.table requis");
    };

    let sql = format!("SELECT row_to_json(t)::text FROM ({inner}) t");
    let db_rows = client
        .query(&sql, &[])
        .await
        .map_err(|e| pg_error("requête PostgreSQL", &e))?;
    let out: Batch = db_rows
        .iter()
        .map(|r| {
            let text: String = r.get(0);
            serde_json::from_str(&text)
                .map_err(|e| anyhow::anyhow!("ligne illisible depuis PostgreSQL : {e}"))
        })
        .collect::<anyhow::Result<_>>()?;
    Ok(single(out))
}

async fn pg_write(
    client: &tokio_postgres::Client,
    params: &Value,
    rows: Batch,
) -> anyhow::Result<Outputs> {
    let table = params
        .get("table")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow::anyhow!("operation write : config.table requis"))?;
    let ident = quote_ident(table)?;
    if rows.is_empty() {
        return Ok(single(rows));
    }

    // Vidage de la table avant insertion (retour test 06). Volontairement APRÈS
    // le test de lot vide : un lot sans ligne ne doit pas effacer la destination.
    if params
        .get("truncate")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        client
            .batch_execute(&format!("TRUNCATE TABLE {ident}"))
            .await
            .map_err(|e| pg_error(&format!("TRUNCATE {table}"), &e))?;
        tracing::debug!("PostgreSQL : table {table} vidée avant insertion");
    }

    let insert = format!(
        "INSERT INTO {ident} SELECT * FROM jsonb_populate_recordset(NULL::{ident}, $1::text::jsonb)"
    );
    let sql = match params
        .get("mode")
        .and_then(Value::as_str)
        .unwrap_or("insert")
    {
        "insert" => insert,
        "upsert" => {
            let keys = params
                .get("conflict_key")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow::anyhow!("mode upsert : config.conflict_key requis"))?;
            let key_list = keys
                .split(',')
                .map(|k| quote_ident(k.trim()))
                .collect::<anyhow::Result<Vec<_>>>()?
                .join(", ");
            let key_names: Vec<&str> = keys.split(',').map(str::trim).collect();
            let first = rows[0]
                .as_object()
                .ok_or_else(|| anyhow::anyhow!("operation write : lignes objets attendues"))?;
            let updates = first
                .keys()
                .filter(|k| !key_names.contains(&k.as_str()))
                .map(|k| quote_ident(k).map(|q| format!("{q} = EXCLUDED.{q}")))
                .collect::<anyhow::Result<Vec<_>>>()?;
            if updates.is_empty() {
                format!("{insert} ON CONFLICT ({key_list}) DO NOTHING")
            } else {
                format!(
                    "{insert} ON CONFLICT ({key_list}) DO UPDATE SET {}",
                    updates.join(", ")
                )
            }
        }
        other => anyhow::bail!("mode d'écriture inconnu : {other} (insert ou upsert)"),
    };

    let payload = serde_json::to_string(&Value::Array(rows.clone()))?;
    let affected = client
        .execute(&sql, &[&payload])
        .await
        .map_err(|e| pg_error(&format!("écriture PostgreSQL dans {table}"), &e))?;
    tracing::debug!("PostgreSQL : {affected} ligne(s) écrites dans {table}");
    Ok(single(rows))
}

/// Liste de colonnes pour un `SELECT` : `*` par défaut, ou la sélection
/// `config.columns` (tableau de noms, retour test 04) quotée contre l'injection.
/// Sélection vide ou absente → `*`.
pub(crate) fn select_columns(params: &Value) -> anyhow::Result<String> {
    match params.get("columns").and_then(Value::as_array) {
        Some(cols) if !cols.is_empty() => {
            let list = cols
                .iter()
                .filter_map(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(quote_ident)
                .collect::<anyhow::Result<Vec<_>>>()?
                .join(", ");
            Ok(if list.is_empty() { "*".to_string() } else { list })
        }
        _ => Ok("*".to_string()),
    }
}

/// Valide et quote un identifiant SQL (`table`, `schema.table`, colonne) —
/// seul rempart contre l'injection via les identifiants, les valeurs passant
/// par des paramètres liés.
pub(crate) fn quote_ident(raw: &str) -> anyhow::Result<String> {
    let parts: Vec<&str> = raw.split('.').collect();
    let valid = |s: &str| {
        !s.is_empty()
            && s.chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    if parts.is_empty() || parts.len() > 2 || !parts.iter().all(|p| valid(p)) {
        anyhow::bail!("identifiant SQL invalide : {raw}");
    }
    Ok(parts
        .iter()
        .map(|p| format!("\"{p}\""))
        .collect::<Vec<_>>()
        .join("."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn select_columns_default_and_subset() {
        use serde_json::json;
        assert_eq!(select_columns(&json!({})).unwrap(), "*");
        assert_eq!(select_columns(&json!({ "columns": [] })).unwrap(), "*");
        assert_eq!(
            select_columns(&json!({ "columns": ["nom", "age"] })).unwrap(),
            "\"nom\", \"age\""
        );
        // Identifiant invalide → rejeté (anti-injection)
        assert!(select_columns(&json!({ "columns": ["a; DROP"] })).is_err());
    }

    #[test]
    fn sql_literals_are_escaped() {
        use serde_json::json;
        assert_eq!(sql_literal(&json!(null)), "NULL");
        assert_eq!(sql_literal(&json!(12)), "12");
        assert_eq!(sql_literal(&json!(true)), "true");
        assert_eq!(sql_literal(&json!("l'ami")), "'l''ami'");
        assert_eq!(sql_literal(&json!({ "a": 1 })), "'{\"a\":1}'");
    }

    #[test]
    fn proc_args_resolve_field_and_const() {
        use serde_json::json;
        let row = json!({ "nom": "Ada", "age": 36 });
        let field = write_arg_literal(&json!({ "from": "field", "value": "nom" }), &row).unwrap();
        assert_eq!(field, "'Ada'");
        let cst = write_arg_literal(&json!({ "from": "const", "value": 7 }), &row).unwrap();
        assert_eq!(cst, "7");
        let absent =
            write_arg_literal(&json!({ "from": "field", "value": "inconnu" }), &row).unwrap();
        assert_eq!(absent, "NULL");
    }

    fn temp_data_dir() -> String {
        let dir = std::env::temp_dir().join(format!("integrateur-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.to_string_lossy().into_owned()
    }

    #[tokio::test]
    async fn file_write_then_read_json() {
        let data_dir = temp_data_dir();
        let rows = vec![json!({ "a": 1 }), json!({ "a": 2 })];
        file_write(&json!({ "path": "t/out.json" }), &data_dir, rows.clone())
            .await
            .unwrap();
        let back = file_read(&json!({ "path": "t/out.json" }), &data_dir)
            .await
            .unwrap();
        assert_eq!(back["output"], rows);
    }

    #[tokio::test]
    async fn file_round_trip_csv_and_jsonl() {
        let data_dir = temp_data_dir();
        let rows = vec![json!({ "n": "Ada" }), json!({ "n": "Tim" })];
        for (path, fmt) in [("t/o.csv", "csv"), ("t/o.jsonl", "jsonl")] {
            file_write(
                &json!({ "path": path, "format": fmt }),
                &data_dir,
                rows.clone(),
            )
            .await
            .unwrap();
            let back = file_read(&json!({ "path": path }), &data_dir)
                .await
                .unwrap();
            assert_eq!(back["output"].len(), 2, "{fmt}");
        }
    }

    #[tokio::test]
    async fn sandbox_blocks_traversal_and_absolute() {
        let data_dir = temp_data_dir();
        for bad in [
            "../secrets.txt",
            "a/../../x",
            "C:\\Windows\\system.ini",
            "/etc/passwd",
        ] {
            let err = file_read(&json!({ "path": bad, "format": "json" }), &data_dir).await;
            assert!(err.is_err(), "chemin accepté à tort : {bad}");
        }
    }

    #[tokio::test]
    async fn excel_round_trip() {
        let data_dir = temp_data_dir();
        let rows = vec![
            json!({ "nom": "Ada", "age": 36.0, "vip": true }),
            json!({ "nom": "Tim", "age": 12.0, "vip": false }),
        ];
        file_write(
            &json!({ "path": "t/personnes.xlsx" }),
            &data_dir,
            rows.clone(),
        )
        .await
        .expect("écriture xlsx");
        let back = file_read(&json!({ "path": "t/personnes.xlsx" }), &data_dir)
            .await
            .expect("lecture xlsx");
        assert_eq!(back["output"], rows);
    }

    #[test]
    fn quote_ident_validates() {
        assert_eq!(quote_ident("clients").unwrap(), "\"clients\"");
        assert_eq!(
            quote_ident("public.clients").unwrap(),
            "\"public\".\"clients\""
        );
        for bad in ["", "1abc", "a-b", "a;drop table x", "a.b.c", "a b"] {
            assert!(quote_ident(bad).is_err(), "accepté à tort : {bad}");
        }
    }

    #[test]
    fn resolve_connection_merges_in_order() {
        let connections = HashMap::from([(
            "conn-1".to_string(),
            json!({
                "connector_type": "postgresql",
                "config": { "host": "db.interne", "port": 5433, "database": "prod" },
                "credentials": { "user": "svc", "password": "s3cret" }
            }),
        )]);
        let node_config = json!({
            "connection_id": "conn-1",
            "operation": "read",
            "table": "clients",
            "database": "override_db"  // le nœud surcharge la connexion
        });
        let merged = resolve_connection(&node_config, &connections).unwrap();
        assert_eq!(merged["host"], "db.interne");
        assert_eq!(merged["password"], "s3cret");
        assert_eq!(merged["database"], "override_db");
        assert_eq!(merged["operation"], "read");

        // connexion non injectée → erreur claire
        let err =
            resolve_connection(&json!({ "connection_id": "absente" }), &connections).unwrap_err();
        assert!(err.to_string().contains("absente"));

        // sans connection_id : config inchangée
        let plain = json!({ "host": "localhost" });
        assert_eq!(resolve_connection(&plain, &HashMap::new()).unwrap(), plain);
    }

    /// Aller-retour réel : nécessite TEST_PG_URL (fourni par la CI).
    #[tokio::test]
    async fn postgres_write_then_read() {
        let Ok(url) = std::env::var("TEST_PG_URL") else {
            eprintln!("TEST_PG_URL absente : test PostgreSQL sauté");
            return;
        };
        let params = json!({ "url": url });
        let client = pg_connect(&params).await.expect("connexion");
        client
            .batch_execute(
                "DROP TABLE IF EXISTS test_connector;
                 CREATE TABLE test_connector (email TEXT PRIMARY KEY, age INT)",
            )
            .await
            .expect("création de la table de test");

        // insert
        let rows = vec![
            json!({ "email": "ada@x.fr", "age": 36 }),
            json!({ "email": "tim@x.fr", "age": 12 }),
        ];
        pg_write(&client, &json!({ "table": "test_connector" }), rows.clone())
            .await
            .expect("insert");

        // upsert : met à jour l'âge d'Ada
        pg_write(
            &client,
            &json!({ "table": "test_connector", "mode": "upsert", "conflict_key": "email" }),
            vec![json!({ "email": "ada@x.fr", "age": 37 })],
        )
        .await
        .expect("upsert");

        // read par requête
        let out = pg_read(
            &client,
            &json!({ "query": "SELECT * FROM test_connector ORDER BY email" }),
        )
        .await
        .expect("read");
        assert_eq!(out["output"].len(), 2);
        assert_eq!(out["output"][0]["age"], 37, "upsert appliqué");

        // read par table + limit
        let out = pg_read(&client, &json!({ "table": "test_connector", "limit": 1 }))
            .await
            .expect("read table");
        assert_eq!(out["output"].len(), 1);

        // seules les requêtes SELECT passent
        let err = pg_read(&client, &json!({ "query": "DELETE FROM test_connector" }))
            .await
            .unwrap_err();
        assert!(err.to_string().contains("SELECT"));
    }

    #[tokio::test]
    async fn http_rejects_bad_config() {
        assert!(http_request(&json!({})).await.is_err());
        assert!(http_request(&json!({ "url": "ftp://x" })).await.is_err());
        assert!(
            http_request(&json!({ "url": "https://x.test", "method": "TRACE" }))
                .await
                .is_err()
        );
    }
}
