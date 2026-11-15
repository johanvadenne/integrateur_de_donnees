//! Parse / encode tabulaires (FT-22) — formats fichier file/ftp/sftp.

use std::collections::BTreeMap;
use std::io::Cursor;
use std::sync::Arc;

use arrow::array::{ArrayRef, StringArray};
use arrow::datatypes::{DataType, Field, Schema};
use arrow::record_batch::RecordBatch;
use calamine::{Data, Reader};
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use parquet::arrow::ArrowWriter;
use parquet::basic::Compression;
use parquet::file::properties::WriterProperties;
use quick_xml::events::{BytesEnd, BytesStart, Event};
use quick_xml::Reader as XmlReader;
use quick_xml::Writer as XmlWriter;
use rust_xlsxwriter::Workbook;
use scraper::{Html, Selector};
use serde_json::Value;

use crate::error::AppError;

#[derive(Debug, Clone, Default)]
pub struct TabularOpts {
    pub sheet: Option<String>,
    pub xml_row_tag: Option<String>,
    pub fixed_widths: Option<Vec<usize>>,
    pub html_table_index: Option<usize>,
    pub pdf_title: Option<String>,
    pub pdf_logo_path: Option<String>,
}

impl TabularOpts {
    pub fn from_config(cfg: &Value) -> Self {
        Self {
            sheet: cfg
                .get("sheet")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string),
            xml_row_tag: cfg
                .get("xml_row_tag")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string),
            fixed_widths: parse_fixed_widths_value(cfg.get("fixed_widths")),
            html_table_index: cfg
                .get("html_table_index")
                .and_then(|v| {
                    v.as_u64()
                        .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
                })
                .map(|n| n as usize),
            pdf_title: cfg
                .get("pdf_title")
                .or_else(|| cfg.get("title"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string),
            pdf_logo_path: cfg
                .get("pdf_logo_path")
                .or_else(|| cfg.get("logo_path"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string),
        }
    }
}

fn parse_fixed_widths_value(v: Option<&Value>) -> Option<Vec<usize>> {
    let v = v?;
    if let Some(arr) = v.as_array() {
        let widths: Vec<usize> = arr
            .iter()
            .filter_map(|x| {
                x.as_u64()
                    .or_else(|| x.as_str().and_then(|s| s.trim().parse().ok()))
                    .map(|n| n as usize)
            })
            .filter(|n| *n > 0)
            .collect();
        return if widths.is_empty() { None } else { Some(widths) };
    }
    if let Some(s) = v.as_str() {
        return parse_fixed_widths_str(s);
    }
    None
}

fn parse_fixed_widths_str(s: &str) -> Option<Vec<usize>> {
    let widths: Vec<usize> = s
        .split(|c: char| c == ',' || c == ';' || c.is_whitespace())
        .filter(|p| !p.is_empty())
        .filter_map(|p| p.parse().ok())
        .filter(|n| *n > 0)
        .collect();
    if widths.is_empty() {
        None
    } else {
        Some(widths)
    }
}

pub fn parse_tabular(
    bytes: &[u8],
    format: &str,
    seps: &[String],
    opts: &TabularOpts,
) -> Result<Vec<Vec<String>>, AppError> {
    match format {
        "csv" | "raw" => parse_delimited(bytes, format, seps),
        "tsv" => parse_delimited(bytes, "tsv", &["tab".into()]),
        "json" => parse_json_tabular(&String::from_utf8_lossy(bytes)),
        "jsonl" => parse_jsonl_tabular(&String::from_utf8_lossy(bytes)),
        "xlsx" | "xls" | "ods" => parse_xlsx(bytes, opts.sheet.as_deref()),
        "xml" => parse_xml(
            &String::from_utf8_lossy(bytes),
            opts.xml_row_tag.as_deref().unwrap_or("row"),
        ),
        "yaml" => parse_yaml_tabular(&String::from_utf8_lossy(bytes)),
        "toml" => parse_toml_tabular(&String::from_utf8_lossy(bytes)),
        "ini" => parse_ini_tabular(&String::from_utf8_lossy(bytes)),
        "md" => parse_md_table(&String::from_utf8_lossy(bytes)),
        "fixed" => parse_fixed(
            &String::from_utf8_lossy(bytes),
            opts.fixed_widths.as_deref().unwrap_or(&[]),
        ),
        "html" => parse_html_table(bytes, opts.html_table_index.unwrap_or(0)),
        "parquet" => parse_parquet(bytes),
        "avro" => parse_avro(bytes),
        "delta" | "iceberg" => parse_parquet(bytes).map_err(|_| {
            AppError::BadRequest(
                "delta/iceberg v0 : fournir un fichier Parquet snapshot (chemin data/*.parquet)"
                    .into(),
            )
        }),
        "pdf" => Err(AppError::BadRequest(
            "PDF : lecture non supportée (cible seule)".into(),
        )),
        other => Err(AppError::BadRequest(format!(
            "format non supporté pour l’exécution : {other}"
        ))),
    }
}

pub fn encode_tabular(
    rows: &[Vec<String>],
    format: &str,
    seps: &[String],
    opts: &TabularOpts,
) -> Result<Vec<u8>, AppError> {
    match format {
        "csv" | "raw" => encode_delimited(rows, format, seps),
        "tsv" => encode_delimited(rows, "tsv", &["tab".into()]),
        "json" => encode_json(rows),
        "jsonl" => encode_jsonl(rows),
        "xlsx" => encode_xlsx(rows, opts.sheet.as_deref()),
        "xml" => encode_xml(rows, opts.xml_row_tag.as_deref().unwrap_or("row")),
        "yaml" => encode_yaml(rows),
        "toml" => encode_toml(rows),
        "ini" => encode_ini(rows),
        "md" => encode_md_table(rows),
        "fixed" => encode_fixed(rows, opts.fixed_widths.as_deref().unwrap_or(&[])),
        "parquet" => encode_parquet(rows),
        "avro" => encode_avro(rows),
        "delta" | "iceberg" => encode_parquet(rows),
        "pdf" => encode_pdf(rows, opts),
        "xls" | "ods" | "html" => Err(AppError::BadRequest(format!(
            "écriture {format} non supportée (lecture seule)"
        ))),
        other => Err(AppError::BadRequest(format!(
            "format cible non supporté : {other}"
        ))),
    }
}

/// Aperçu borné pour l’UI (Lire / test connexion fichier).
pub fn preview_tabular(bytes: &[u8], format: &str, opts: &TabularOpts) -> Value {
    match parse_tabular(bytes, format, &[], opts) {
        Ok(rows) if !rows.is_empty() => {
            let limited: Vec<Vec<String>> = rows.into_iter().take(21).collect();
            serde_json::json!({ "rows": limited })
        }
        _ => {
            let text = String::from_utf8_lossy(bytes);
            serde_json::json!({ "raw": text.chars().take(2000).collect::<String>() })
        }
    }
}

fn sep_char(name: &str) -> char {
    match name {
        "semicolon" => ';',
        "colon" => ':',
        "tab" => '\t',
        "pipe" => '|',
        "newline" => '\n',
        _ => ',',
    }
}

fn column_sep(seps: &[String]) -> char {
    seps.iter()
        .find(|s| s.as_str() != "newline")
        .map(|s| sep_char(s))
        .unwrap_or(',')
}

fn parse_delimited(
    bytes: &[u8],
    format: &str,
    seps: &[String],
) -> Result<Vec<Vec<String>>, AppError> {
    let text = String::from_utf8_lossy(bytes);
    let col = match format {
        "csv" => seps
            .iter()
            .find(|s| s.as_str() != "newline")
            .map(|s| sep_char(s))
            .unwrap_or(','),
        "tsv" => '\t',
        _ => column_sep(seps),
    };
    let rows: Vec<Vec<String>> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            line.split(col)
                .map(|c| c.trim().trim_matches('"').to_string())
                .collect()
        })
        .collect();
    Ok(rows)
}

fn encode_delimited(
    rows: &[Vec<String>],
    format: &str,
    seps: &[String],
) -> Result<Vec<u8>, AppError> {
    let col = match format {
        "csv" => seps
            .iter()
            .find(|s| s.as_str() != "newline")
            .map(|s| sep_char(s))
            .unwrap_or(','),
        "tsv" => '\t',
        _ => column_sep(seps),
    };
    let mut out = String::new();
    for (i, row) in rows.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        for (j, cell) in row.iter().enumerate() {
            if j > 0 {
                out.push(col);
            }
            if cell.contains(col) || cell.contains('"') || cell.contains('\n') {
                out.push('"');
                out.push_str(&cell.replace('"', "\"\""));
                out.push('"');
            } else {
                out.push_str(cell);
            }
        }
    }
    if !out.is_empty() {
        out.push('\n');
    }
    Ok(out.into_bytes())
}

fn value_cell(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn objects_to_tabular(objs: &[serde_json::Map<String, Value>]) -> Vec<Vec<String>> {
    let mut headers = Vec::new();
    for obj in objs {
        for k in obj.keys() {
            if !headers.iter().any(|h| h == k) {
                headers.push(k.clone());
            }
        }
    }
    let mut rows = Vec::with_capacity(objs.len() + 1);
    rows.push(headers.clone());
    for obj in objs {
        rows.push(
            headers
                .iter()
                .map(|h| obj.get(h).map(value_cell).unwrap_or_default())
                .collect(),
        );
    }
    rows
}

fn parse_json_tabular(text: &str) -> Result<Vec<Vec<String>>, AppError> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let parsed: Value = serde_json::from_str(trimmed)
        .map_err(|e| AppError::BadRequest(format!("JSON invalide : {e}")))?;
    let objs: Vec<serde_json::Map<String, Value>> = match parsed {
        Value::Array(arr) => {
            let mut out = Vec::with_capacity(arr.len());
            for (i, item) in arr.into_iter().enumerate() {
                match item {
                    Value::Object(map) => out.push(map),
                    other => {
                        return Err(AppError::BadRequest(format!(
                            "JSON : élément {i} n’est pas un objet ({other})"
                        )))
                    }
                }
            }
            out
        }
        Value::Object(map) => vec![map],
        other => {
            return Err(AppError::BadRequest(format!(
                "JSON : attendu array/objet, reçu {other}"
            )))
        }
    };
    Ok(objects_to_tabular(&objs))
}

fn parse_jsonl_tabular(text: &str) -> Result<Vec<Vec<String>>, AppError> {
    let mut objs = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let parsed: Value = serde_json::from_str(line)
            .map_err(|e| AppError::BadRequest(format!("JSONL ligne {} : {e}", i + 1)))?;
        match parsed {
            Value::Object(map) => objs.push(map),
            other => {
                return Err(AppError::BadRequest(format!(
                    "JSONL ligne {} : attendu un objet ({other})",
                    i + 1
                )))
            }
        }
    }
    Ok(objects_to_tabular(&objs))
}

fn encode_json(rows: &[Vec<String>]) -> Result<Vec<u8>, AppError> {
    if rows.is_empty() {
        return Ok(b"[]\n".to_vec());
    }
    let headers = &rows[0];
    let mut arr = Vec::with_capacity(rows.len().saturating_sub(1));
    for row in rows.iter().skip(1) {
        let mut map = serde_json::Map::new();
        for (i, h) in headers.iter().enumerate() {
            map.insert(
                h.clone(),
                Value::String(row.get(i).cloned().unwrap_or_default()),
            );
        }
        arr.push(Value::Object(map));
    }
    let mut bytes = serde_json::to_vec_pretty(&Value::Array(arr))
        .map_err(|e| AppError::BadRequest(format!("encode JSON : {e}")))?;
    bytes.push(b'\n');
    Ok(bytes)
}

fn encode_jsonl(rows: &[Vec<String>]) -> Result<Vec<u8>, AppError> {
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let headers = &rows[0];
    let mut out = String::new();
    for row in rows.iter().skip(1) {
        let mut map = serde_json::Map::new();
        for (i, h) in headers.iter().enumerate() {
            map.insert(
                h.clone(),
                Value::String(row.get(i).cloned().unwrap_or_default()),
            );
        }
        let line = serde_json::to_string(&Value::Object(map))
            .map_err(|e| AppError::BadRequest(format!("encode JSONL : {e}")))?;
        out.push_str(&line);
        out.push('\n');
    }
    Ok(out.into_bytes())
}

fn rows_to_objects(rows: &[Vec<String>]) -> Vec<serde_json::Map<String, Value>> {
    if rows.is_empty() {
        return Vec::new();
    }
    let headers = &rows[0];
    rows.iter()
        .skip(1)
        .map(|row| {
            let mut map = serde_json::Map::new();
            for (i, h) in headers.iter().enumerate() {
                map.insert(
                    h.clone(),
                    Value::String(row.get(i).cloned().unwrap_or_default()),
                );
            }
            map
        })
        .collect()
}

fn yaml_to_json(v: serde_yaml::Value) -> Result<Value, AppError> {
    serde_json::to_value(v).map_err(|e| AppError::BadRequest(format!("YAML→JSON : {e}")))
}

fn parse_yaml_tabular(text: &str) -> Result<Vec<Vec<String>>, AppError> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let yaml: serde_yaml::Value = serde_yaml::from_str(trimmed)
        .map_err(|e| AppError::BadRequest(format!("YAML invalide : {e}")))?;
    let json = yaml_to_json(yaml)?;
    parse_json_tabular(&json.to_string())
}

fn encode_yaml(rows: &[Vec<String>]) -> Result<Vec<u8>, AppError> {
    let objs = rows_to_objects(rows);
    let arr: Vec<Value> = objs.into_iter().map(Value::Object).collect();
    let yaml = serde_yaml::to_string(&arr)
        .map_err(|e| AppError::BadRequest(format!("encode YAML : {e}")))?;
    Ok(yaml.into_bytes())
}

fn toml_to_json(v: toml::Value) -> Result<Value, AppError> {
    serde_json::to_value(v).map_err(|e| AppError::BadRequest(format!("TOML→JSON : {e}")))
}

fn parse_toml_tabular(text: &str) -> Result<Vec<Vec<String>>, AppError> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let parsed: toml::Value = trimmed
        .parse()
        .map_err(|e| AppError::BadRequest(format!("TOML invalide : {e}")))?;
    // Array of tables at root isn't valid TOML; accept `items = [{...}, ...]` or root table.
    let json = match parsed {
        toml::Value::Table(mut table) => {
            if let Some(toml::Value::Array(arr)) = table.remove("items") {
                if arr.iter().all(|v| v.is_table()) {
                    toml_to_json(toml::Value::Array(arr))?
                } else {
                    return Err(AppError::BadRequest(
                        "TOML : `items` doit être un tableau de tables".into(),
                    ));
                }
            } else {
                // Single root table → one row (flatten top-level scalars + nested as string).
                toml_to_json(toml::Value::Table(table))?
            }
        }
        other => toml_to_json(other)?,
    };
    match &json {
        Value::Array(_) | Value::Object(_) => parse_json_tabular(&json.to_string()),
        other => Err(AppError::BadRequest(format!(
            "TOML : attendu table / items[], reçu {other}"
        ))),
    }
}

fn toml_escape_key(k: &str) -> String {
    if k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') && !k.is_empty() {
        k.to_string()
    } else {
        format!("\"{}\"", k.replace('"', "\\\""))
    }
}

fn toml_escape_str(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

fn encode_toml(rows: &[Vec<String>]) -> Result<Vec<u8>, AppError> {
    let objs = rows_to_objects(rows);
    let mut out = String::from("items = [\n");
    for obj in objs {
        out.push_str("  { ");
        let mut first = true;
        for (k, v) in obj {
            if !first {
                out.push_str(", ");
            }
            first = false;
            out.push_str(&toml_escape_key(&k));
            out.push_str(" = ");
            out.push_str(&toml_escape_str(&value_cell(&v)));
        }
        out.push_str(" },\n");
    }
    out.push_str("]\n");
    Ok(out.into_bytes())
}

fn parse_ini_tabular(text: &str) -> Result<Vec<Vec<String>>, AppError> {
    let mut sections: Vec<(String, BTreeMap<String, String>)> = Vec::new();
    let mut current: Option<(String, BTreeMap<String, String>)> = None;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') && line.len() >= 2 {
            if let Some(prev) = current.take() {
                sections.push(prev);
            }
            current = Some((line[1..line.len() - 1].trim().to_string(), BTreeMap::new()));
            continue;
        }
        let (k, v) = if let Some((a, b)) = line.split_once('=') {
            (a.trim(), b.trim())
        } else if let Some((a, b)) = line.split_once(':') {
            (a.trim(), b.trim())
        } else {
            continue;
        };
        if k.is_empty() {
            continue;
        }
        if current.is_none() {
            current = Some(("default".into(), BTreeMap::new()));
        }
        if let Some((_, map)) = current.as_mut() {
            map.insert(k.to_string(), v.to_string());
        }
    }
    if let Some(prev) = current.take() {
        sections.push(prev);
    }
    if sections.is_empty() {
        return Ok(Vec::new());
    }
    let mut headers = vec!["section".to_string()];
    for (_, map) in &sections {
        for k in map.keys() {
            if !headers.iter().any(|h| h == k) {
                headers.push(k.clone());
            }
        }
    }
    let mut rows = vec![headers.clone()];
    for (section, map) in sections {
        let mut row = Vec::with_capacity(headers.len());
        for h in &headers {
            if h == "section" {
                row.push(section.clone());
            } else {
                row.push(map.get(h).cloned().unwrap_or_default());
            }
        }
        rows.push(row);
    }
    Ok(rows)
}

fn encode_ini(rows: &[Vec<String>]) -> Result<Vec<u8>, AppError> {
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let headers = &rows[0];
    let section_idx = headers.iter().position(|h| h == "section");
    let mut out = String::new();
    for row in rows.iter().skip(1) {
        let section = section_idx
            .and_then(|i| row.get(i))
            .map(|s| s.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("default");
        out.push('[');
        out.push_str(section);
        out.push_str("]\n");
        for (i, h) in headers.iter().enumerate() {
            if Some(i) == section_idx {
                continue;
            }
            let val = row.get(i).map(|s| s.as_str()).unwrap_or("");
            out.push_str(h);
            out.push('=');
            out.push_str(val);
            out.push('\n');
        }
        out.push('\n');
    }
    Ok(out.into_bytes())
}

fn is_md_sep_row(cells: &[String]) -> bool {
    !cells.is_empty()
        && cells.iter().all(|c| {
            let t = c.trim();
            !t.is_empty()
                && t.chars()
                    .all(|ch| ch == '-' || ch == ':' || ch == ' ')
        })
}

fn parse_md_table_line(line: &str) -> Option<Vec<String>> {
    let t = line.trim();
    if !t.starts_with('|') {
        return None;
    }
    let inner = t.trim_matches('|');
    let cells: Vec<String> = inner
        .split('|')
        .map(|c| c.trim().to_string())
        .collect();
    if cells.is_empty() {
        return None;
    }
    Some(cells)
}

fn parse_md_table(text: &str) -> Result<Vec<Vec<String>>, AppError> {
    let mut rows = Vec::new();
    for line in text.lines() {
        if let Some(cells) = parse_md_table_line(line) {
            if is_md_sep_row(&cells) {
                continue;
            }
            rows.push(cells);
        } else if !rows.is_empty() {
            // End of first table.
            break;
        }
    }
    if rows.is_empty() {
        return Err(AppError::BadRequest(
            "Markdown : aucune table GFM trouvée".into(),
        ));
    }
    Ok(rows)
}

fn encode_md_table(rows: &[Vec<String>]) -> Result<Vec<u8>, AppError> {
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let width = rows.iter().map(|r| r.len()).max().unwrap_or(0);
    let mut out = String::new();
    for (i, row) in rows.iter().enumerate() {
        out.push('|');
        for c in 0..width {
            out.push(' ');
            out.push_str(row.get(c).map(|s| s.as_str()).unwrap_or(""));
            out.push_str(" |");
        }
        out.push('\n');
        if i == 0 {
            out.push('|');
            for _ in 0..width {
                out.push_str(" --- |");
            }
            out.push('\n');
        }
    }
    Ok(out.into_bytes())
}

fn parse_fixed(text: &str, widths: &[usize]) -> Result<Vec<Vec<String>>, AppError> {
    if widths.is_empty() {
        return Err(AppError::BadRequest(
            "fixed : fixed_widths requis (ex. 10,20,15)".into(),
        ));
    }
    let mut rows = Vec::new();
    for line in text.lines() {
        if line.is_empty() {
            continue;
        }
        let mut cols = Vec::with_capacity(widths.len());
        let mut offset = 0usize;
        for &w in widths {
            let end = (offset + w).min(line.len());
            let cell = if offset < line.len() {
                line[offset..end].trim().to_string()
            } else {
                String::new()
            };
            cols.push(cell);
            offset += w;
        }
        rows.push(cols);
    }
    Ok(rows)
}

fn encode_fixed(rows: &[Vec<String>], widths: &[usize]) -> Result<Vec<u8>, AppError> {
    if widths.is_empty() {
        return Err(AppError::BadRequest(
            "fixed : fixed_widths requis pour l’écriture".into(),
        ));
    }
    let mut out = String::new();
    for row in rows {
        for (i, &w) in widths.iter().enumerate() {
            let cell = row.get(i).map(|s| s.as_str()).unwrap_or("");
            if cell.len() > w {
                out.push_str(&cell[..w]);
            } else {
                out.push_str(cell);
                for _ in cell.len()..w {
                    out.push(' ');
                }
            }
        }
        out.push('\n');
    }
    Ok(out.into_bytes())
}

fn parse_html_table(bytes: &[u8], table_index: usize) -> Result<Vec<Vec<String>>, AppError> {
    let text = String::from_utf8_lossy(bytes);
    let doc = Html::parse_document(&text);
    let table_sel =
        Selector::parse("table").map_err(|_| AppError::BadRequest("sélecteur HTML".into()))?;
    let tr_sel =
        Selector::parse("tr").map_err(|_| AppError::BadRequest("sélecteur HTML".into()))?;
    let cell_sel = Selector::parse("th, td")
        .map_err(|_| AppError::BadRequest("sélecteur HTML".into()))?;
    let table = doc
        .select(&table_sel)
        .nth(table_index)
        .ok_or_else(|| {
            AppError::BadRequest(format!(
                "HTML : table index {table_index} introuvable"
            ))
        })?;
    let mut rows = Vec::new();
    for tr in table.select(&tr_sel) {
        let cells: Vec<String> = tr
            .select(&cell_sel)
            .map(|c| c.text().collect::<String>().trim().to_string())
            .collect();
        if !cells.is_empty() {
            rows.push(cells);
        }
    }
    if rows.is_empty() {
        return Err(AppError::BadRequest("HTML : table vide".into()));
    }
    Ok(rows)
}

fn excel_cell_string(cell: &Data) -> String {
    match cell {
        Data::Empty => String::new(),
        Data::String(s) => s.clone(),
        Data::Float(f) => {
            if f.fract() == 0.0 && *f >= i64::MIN as f64 && *f <= i64::MAX as f64 {
                format!("{}", *f as i64)
            } else {
                f.to_string()
            }
        }
        Data::Int(i) => i.to_string(),
        Data::Bool(b) => b.to_string(),
        Data::DateTime(dt) => dt.as_f64().to_string(),
        Data::DateTimeIso(s) | Data::DurationIso(s) => s.clone(),
        Data::Error(e) => format!("#ERREUR {e:?}"),
    }
}

/// Noms des feuilles d’un classeur (xlsx / xls / ods via calamine).
pub fn list_xlsx_sheets(bytes: &[u8]) -> Result<Vec<String>, AppError> {
    let cursor = Cursor::new(bytes.to_vec());
    let workbook: calamine::Sheets<_> = calamine::open_workbook_auto_from_rs(cursor)
        .map_err(|e| AppError::BadRequest(format!("classeur illisible : {e}")))?;
    let names = workbook.sheet_names();
    if names.is_empty() {
        return Err(AppError::BadRequest("classeur sans feuille".into()));
    }
    Ok(names)
}

fn parse_xlsx(bytes: &[u8], sheet: Option<&str>) -> Result<Vec<Vec<String>>, AppError> {
    let cursor = Cursor::new(bytes.to_vec());
    let mut workbook = calamine::open_workbook_auto_from_rs(cursor)
        .map_err(|e| AppError::BadRequest(format!("Excel illisible : {e}")))?;
    let sheet_name = match sheet {
        Some(name) => name.to_string(),
        None => workbook
            .sheet_names()
            .first()
            .cloned()
            .ok_or_else(|| AppError::BadRequest("classeur Excel sans feuille".into()))?,
    };
    let range = workbook
        .worksheet_range(&sheet_name)
        .map_err(|e| AppError::BadRequest(format!("feuille « {sheet_name} » : {e}")))?;

    let mut rows_iter = range.rows();
    let headers: Vec<String> = match rows_iter.next() {
        Some(r) => r
            .iter()
            .enumerate()
            .map(|(i, cell)| {
                let name = excel_cell_string(cell);
                if name.trim().is_empty() {
                    format!("col_{i}")
                } else {
                    name.trim().to_string()
                }
            })
            .collect(),
        None => return Ok(Vec::new()),
    };
    let mut out = Vec::new();
    out.push(headers.clone());
    for row in rows_iter {
        let cells: Vec<String> = (0..headers.len())
            .map(|i| row.get(i).map(excel_cell_string).unwrap_or_default())
            .collect();
        if cells.iter().all(|c| c.trim().is_empty()) {
            continue;
        }
        out.push(cells);
    }
    Ok(out)
}

fn encode_xlsx(rows: &[Vec<String>], sheet: Option<&str>) -> Result<Vec<u8>, AppError> {
    let mut workbook = Workbook::new();
    let worksheet = workbook.add_worksheet();
    if let Some(name) = sheet {
        let safe: String = name
            .chars()
            .map(|c| if c == '\\' || c == '/' || c == '?' || c == '*' || c == '[' || c == ']' {
                '_'
            } else {
                c
            })
            .take(31)
            .collect();
        if !safe.is_empty() {
            worksheet
                .set_name(&safe)
                .map_err(|e| AppError::BadRequest(format!("nom de feuille Excel : {e}")))?;
        }
    }
    for (r, row) in rows.iter().enumerate() {
        for (c, cell) in row.iter().enumerate() {
            if c > u16::MAX as usize {
                break;
            }
            worksheet
                .write(r as u32, c as u16, cell.as_str())
                .map_err(|e| AppError::BadRequest(format!("écriture Excel : {e}")))?;
        }
    }
    workbook
        .save_to_buffer()
        .map_err(|e| AppError::BadRequest(format!("génération Excel : {e}")))
}

fn local_name(name: &str) -> String {
    name.rsplit(':').next().unwrap_or(name).to_string()
}

fn attr_key(attr: &quick_xml::events::attributes::Attribute<'_>) -> String {
    local_name(attr.key.local_name().as_ref())
}

fn attr_val(attr: &quick_xml::events::attributes::Attribute<'_>) -> String {
    attr.value.to_string()
}

fn parse_xml(text: &str, row_tag: &str) -> Result<Vec<Vec<String>>, AppError> {
    let mut reader = XmlReader::from_str(text);
    reader.config_mut().trim_text(true);
    let mut buf = Vec::new();
    let mut objs: Vec<serde_json::Map<String, Value>> = Vec::new();
    let mut in_row = false;
    let mut depth = 0i32;
    let mut current = serde_json::Map::new();
    let mut child_name: Option<String> = None;
    let mut child_text = String::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let name = local_name(e.name().as_ref());
                if !in_row && name == row_tag {
                    in_row = true;
                    depth = 1;
                    current = serde_json::Map::new();
                    for attr in e.attributes().flatten() {
                        current.insert(attr_key(&attr), Value::String(attr_val(&attr)));
                    }
                } else if in_row {
                    depth += 1;
                    if depth == 2 {
                        child_name = Some(name);
                        child_text.clear();
                        for attr in e.attributes().flatten() {
                            let key = format!(
                                "{}.{}",
                                child_name.as_deref().unwrap_or("field"),
                                attr_key(&attr)
                            );
                            current.insert(key, Value::String(attr_val(&attr)));
                        }
                    }
                }
            }
            Ok(Event::Empty(e)) => {
                let name = local_name(e.name().as_ref());
                if !in_row && name == row_tag {
                    let mut obj = serde_json::Map::new();
                    for attr in e.attributes().flatten() {
                        obj.insert(attr_key(&attr), Value::String(attr_val(&attr)));
                    }
                    if !obj.is_empty() {
                        objs.push(obj);
                    }
                } else if in_row && depth == 1 {
                    let mut val = String::new();
                    for attr in e.attributes().flatten() {
                        if attr_key(&attr) == "value" {
                            val = attr_val(&attr);
                        }
                    }
                    current.insert(name, Value::String(val));
                }
            }
            Ok(Event::Text(t)) => {
                if in_row && depth == 2 {
                    child_text.push_str(t.as_ref());
                }
            }
            Ok(Event::End(e)) => {
                let name = local_name(e.name().as_ref());
                if in_row {
                    if depth == 2 {
                        if let Some(key) = child_name.take() {
                            current.insert(key, Value::String(child_text.clone()));
                            child_text.clear();
                        }
                    }
                    depth -= 1;
                    if depth <= 0 && name == row_tag {
                        if !current.is_empty() {
                            objs.push(std::mem::take(&mut current));
                        }
                        in_row = false;
                        depth = 0;
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                return Err(AppError::BadRequest(format!("XML invalide : {e}")));
            }
            _ => {}
        }
        buf.clear();
    }

    if objs.is_empty() {
        return Err(AppError::BadRequest(format!(
            "XML : aucun élément « {row_tag} » trouvé"
        )));
    }
    Ok(objects_to_tabular(&objs))
}

fn encode_xml(rows: &[Vec<String>], row_tag: &str) -> Result<Vec<u8>, AppError> {
    let mut writer = XmlWriter::new_with_indent(Cursor::new(Vec::new()), b' ', 2);
    writer
        .write_event(Event::Start(BytesStart::new("rows")))
        .map_err(|e| AppError::BadRequest(format!("encode XML : {e}")))?;
    if rows.is_empty() {
        writer
            .write_event(Event::End(BytesEnd::new("rows")))
            .map_err(|e| AppError::BadRequest(format!("encode XML : {e}")))?;
        return Ok(writer.into_inner().into_inner());
    }
    let headers = &rows[0];
    for row in rows.iter().skip(1) {
        let mut start = BytesStart::new(row_tag);
        for (i, h) in headers.iter().enumerate() {
            let key = if h.trim().is_empty() {
                format!("col_{i}")
            } else {
                h.replace(['<', '>', '&', '"', '\''], "_")
            };
            let val = row.get(i).cloned().unwrap_or_default();
            start.push_attribute((key.as_str(), val.as_str()));
        }
        writer
            .write_event(Event::Empty(start))
            .map_err(|e| AppError::BadRequest(format!("encode XML : {e}")))?;
    }
    writer
        .write_event(Event::End(BytesEnd::new("rows")))
        .map_err(|e| AppError::BadRequest(format!("encode XML : {e}")))?;
    Ok(writer.into_inner().into_inner())
}

pub fn parse_parquet(bytes: &[u8]) -> Result<Vec<Vec<String>>, AppError> {
    let data = bytes::Bytes::copy_from_slice(bytes);
    let builder = ParquetRecordBatchReaderBuilder::try_new(data)
        .map_err(|e| AppError::BadRequest(format!("Parquet illisible : {e}")))?;
    let schema = builder.schema().clone();
    let headers: Vec<String> = schema.fields().iter().map(|f| f.name().to_string()).collect();
    if headers.is_empty() {
        return Ok(Vec::new());
    }
    let reader = builder
        .build()
        .map_err(|e| AppError::BadRequest(format!("Parquet lecteur : {e}")))?;
    let mut out = vec![headers.clone()];
    for batch in reader {
        let batch = batch.map_err(|e| AppError::BadRequest(format!("Parquet batch : {e}")))?;
        for row_idx in 0..batch.num_rows() {
            let mut row = Vec::with_capacity(headers.len());
            for col_idx in 0..batch.num_columns() {
                let col = batch.column(col_idx);
                row.push(arrow_cell_to_string(col, row_idx));
            }
            out.push(row);
        }
    }
    Ok(out)
}

fn arrow_cell_to_string(col: &ArrayRef, row_idx: usize) -> String {
    if col.is_null(row_idx) {
        return String::new();
    }
    if let Some(arr) = col.as_any().downcast_ref::<StringArray>() {
        return arr.value(row_idx).to_string();
    }
    arrow::util::display::array_value_to_string(col, row_idx).unwrap_or_default()
}

pub fn encode_parquet(rows: &[Vec<String>]) -> Result<Vec<u8>, AppError> {
    if rows.is_empty() {
        return Err(AppError::BadRequest(
            "Parquet : aucune donnée à écrire".into(),
        ));
    }
    let headers = &rows[0];
    if headers.is_empty() {
        return Err(AppError::BadRequest(
            "Parquet : en-têtes manquants".into(),
        ));
    }
    let fields: Vec<Field> = headers
        .iter()
        .enumerate()
        .map(|(i, h)| {
            let name = if h.trim().is_empty() {
                format!("col_{i}")
            } else {
                h.clone()
            };
            Field::new(name, DataType::Utf8, true)
        })
        .collect();
    let schema = Arc::new(Schema::new(fields));
    let mut columns: Vec<ArrayRef> = Vec::with_capacity(headers.len());
    for col_idx in 0..headers.len() {
        let values: Vec<Option<String>> = rows
            .iter()
            .skip(1)
            .map(|row| Some(row.get(col_idx).cloned().unwrap_or_default()))
            .collect();
        columns.push(Arc::new(StringArray::from(values)));
    }
    let batch = RecordBatch::try_new(schema.clone(), columns)
        .map_err(|e| AppError::BadRequest(format!("Parquet batch : {e}")))?;
    let mut buffer = Cursor::new(Vec::new());
    let props = WriterProperties::builder()
        .set_compression(Compression::SNAPPY)
        .build();
    let mut writer = ArrowWriter::try_new(&mut buffer, schema, Some(props))
        .map_err(|e| AppError::BadRequest(format!("Parquet writer : {e}")))?;
    writer
        .write(&batch)
        .map_err(|e| AppError::BadRequest(format!("Parquet write : {e}")))?;
    writer
        .close()
        .map_err(|e| AppError::BadRequest(format!("Parquet close : {e}")))?;
    Ok(buffer.into_inner())
}

/// Normalise les logical types Avro déjà désérialisés en JSON (date/timestamp/decimal → string).
pub fn avro_logical_to_strings(v: serde_json::Value) -> serde_json::Value {
    match v {
        serde_json::Value::Object(map) => {
            let mut out = serde_json::Map::new();
            for (k, val) in map {
                out.insert(k, avro_logical_to_strings(val));
            }
            serde_json::Value::Object(out)
        }
        serde_json::Value::Array(arr) => {
            serde_json::Value::Array(arr.into_iter().map(avro_logical_to_strings).collect())
        }
        serde_json::Value::Number(n) => serde_json::Value::String(n.to_string()),
        other => other,
    }
}

fn parse_avro(bytes: &[u8]) -> Result<Vec<Vec<String>>, AppError> {
    use apache_avro::{from_value, Reader};
    use serde_json::Value as JsonValue;
    let reader = Reader::new(bytes).map_err(|e| AppError::BadRequest(format!("Avro : {e}")))?;
    let mut docs: Vec<JsonValue> = Vec::new();
    for value in reader {
        let v = value.map_err(|e| AppError::BadRequest(format!("Avro record : {e}")))?;
        let json: JsonValue =
            from_value(&v).map_err(|e| AppError::BadRequest(format!("Avro→JSON : {e}")))?;
        docs.push(avro_logical_to_strings(json));
    }
    Ok(crate::connectors::tabular_json::docs_to_tabular(&docs))
}

fn encode_avro(rows: &[Vec<String>]) -> Result<Vec<u8>, AppError> {
    use apache_avro::types::{Record, Value as AvroValue};
    use apache_avro::{Schema, Writer};
    if rows.is_empty() {
        return Err(AppError::BadRequest("Avro : aucune donnée".into()));
    }
    let headers = &rows[0];
    if headers.is_empty() {
        return Err(AppError::BadRequest("Avro : en-têtes manquants".into()));
    }
    let names: Vec<String> = headers
        .iter()
        .enumerate()
        .map(|(i, h)| {
            if h.trim().is_empty() {
                format!("col_{i}")
            } else {
                h.chars()
                    .map(|c| {
                        if c.is_ascii_alphanumeric() || c == '_' {
                            c
                        } else {
                            '_'
                        }
                    })
                    .collect()
            }
        })
        .collect();
    let fields: Vec<String> = names
        .iter()
        .map(|name| format!(r#"{{"name":"{name}","type":"string"}}"#))
        .collect();
    let schema_str = format!(
        r#"{{"type":"record","name":"Row","fields":[{}]}}"#,
        fields.join(",")
    );
    let schema = Schema::parse_str(&schema_str)
        .map_err(|e| AppError::BadRequest(format!("Avro schema : {e}")))?;
    let mut buffer = Vec::new();
    let mut writer = Writer::new(&schema, &mut buffer);
    for row in rows.iter().skip(1) {
        let mut record = Record::new(&schema)
            .ok_or_else(|| AppError::BadRequest("Avro record".into()))?;
        for (i, name) in names.iter().enumerate() {
            let val = row.get(i).cloned().unwrap_or_default();
            record.put(name, AvroValue::String(val));
        }
        writer
            .append(record)
            .map_err(|e| AppError::BadRequest(format!("Avro append : {e}")))?;
    }
    writer
        .flush()
        .map_err(|e| AppError::BadRequest(format!("Avro flush : {e}")))?;
    Ok(buffer)
}

fn encode_pdf(rows: &[Vec<String>], opts: &TabularOpts) -> Result<Vec<u8>, AppError> {
    use printpdf::*;
    use std::io::BufWriter;
    if rows.is_empty() {
        return Err(AppError::BadRequest("PDF : aucune donnée".into()));
    }
    let title = opts
        .pdf_title
        .clone()
        .unwrap_or_else(|| "BorderFlow".into());
    let (doc, page1, layer1) = PdfDocument::new(&title, Mm(210.0), Mm(297.0), "Layer 1");
    let mut current_page = page1;
    let mut layer = doc.get_page(current_page).get_layer(layer1);
    let font = doc
        .add_builtin_font(BuiltinFont::Helvetica)
        .map_err(|_| AppError::Internal)?;
    let mut y = 280.0;
    layer.use_text(&title, 14.0, Mm(12.0), Mm(y), &font);
    y -= 10.0;
    if let Some(logo) = opts.pdf_logo_path.as_deref() {
        if let Ok(bytes) = std::fs::read(logo) {
            // Mention logo path in header (embedded image optional — printpdf JPEG only)
            let _ = bytes;
            layer.use_text(
                format!("logo: {logo}"),
                8.0,
                Mm(12.0),
                Mm(y),
                &font,
            );
            y -= 6.0;
        }
    }
    let col_count = rows.first().map(|r| r.len()).unwrap_or(1).max(1);
    let col_w = (180.0 / col_count as f32).clamp(20.0, 90.0);
    for (ri, row) in rows.iter().enumerate() {
        if y < 20.0 {
            let (np, nl) = doc.add_page(Mm(210.0), Mm(297.0), "Layer 1");
            current_page = np;
            layer = doc.get_page(current_page).get_layer(nl);
            y = 280.0;
        }
        let mut x = 12.0_f32;
        for cell in row.iter().take(8) {
            let text = if cell.len() > 24 {
                format!("{}…", &cell[..24])
            } else {
                cell.clone()
            };
            let size = if ri == 0 { 9.0 } else { 8.0 };
            layer.use_text(text, size, Mm(x), Mm(y), &font);
            x += col_w;
        }
        y -= 6.0;
    }
    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut buf = BufWriter::new(&mut cursor);
        doc.save(&mut buf)
            .map_err(|e| AppError::BadRequest(format!("PDF : {e}")))?;
    }
    Ok(cursor.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_roundtrip_headers() {
        let raw = br#"[{"a":"1","b":"2"},{"a":"3","b":"4"}]"#;
        let rows = parse_tabular(raw, "json", &[], &TabularOpts::default()).unwrap();
        assert_eq!(rows[0], vec!["a", "b"]);
        let encoded = encode_tabular(&rows, "jsonl", &[], &TabularOpts::default()).unwrap();
        let text = String::from_utf8(encoded).unwrap();
        assert!(text.lines().count() >= 2);
    }

    #[test]
    fn xlsx_roundtrip() {
        let rows = vec![
            vec!["id".into(), "nom".into()],
            vec!["1".into(), "Ada".into()],
            vec!["2".into(), "Bob".into()],
        ];
        let bytes = encode_tabular(&rows, "xlsx", &[], &TabularOpts::default()).unwrap();
        let back = parse_tabular(&bytes, "xlsx", &[], &TabularOpts::default()).unwrap();
        assert_eq!(back[0], rows[0]);
        assert_eq!(back[1], rows[1]);
        assert_eq!(back[2], rows[2]);
    }

    #[test]
    fn xml_roundtrip() {
        let rows = vec![
            vec!["id".into(), "ville".into()],
            vec!["10".into(), "Paris".into()],
        ];
        let opts = TabularOpts {
            xml_row_tag: Some("item".into()),
            ..Default::default()
        };
        let bytes = encode_tabular(&rows, "xml", &[], &opts).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("<item"));
        let back = parse_tabular(&bytes, "xml", &[], &opts).unwrap();
        assert_eq!(back[0], rows[0]);
        assert_eq!(back[1], rows[1]);
    }

    #[test]
    fn parquet_roundtrip() {
        let rows = vec![
            vec!["a".into(), "b".into()],
            vec!["x".into(), "y".into()],
            vec!["u".into(), "v".into()],
        ];
        let bytes = encode_tabular(&rows, "parquet", &[], &TabularOpts::default()).unwrap();
        let back = parse_tabular(&bytes, "parquet", &[], &TabularOpts::default()).unwrap();
        assert_eq!(back[0], rows[0]);
        assert_eq!(back[1], rows[1]);
        assert_eq!(back[2], rows[2]);
    }

    /// FT-75 — familles csv / parquet / avro (campagne formats).
    #[test]
    fn ft75_format_families() {
        let rows = vec![
            vec!["id".into(), "name".into()],
            vec!["1".into(), "Ada".into()],
            vec!["2".into(), "Bob".into()],
        ];
        for fmt in ["csv", "parquet", "avro"] {
            let seps = if fmt == "csv" {
                vec!["comma".into(), "newline".into()]
            } else {
                vec![]
            };
            let bytes = encode_tabular(&rows, fmt, &seps, &TabularOpts::default()).unwrap();
            assert!(!bytes.is_empty(), "{fmt} encode vide");
            let back = parse_tabular(&bytes, fmt, &seps, &TabularOpts::default()).unwrap();
            assert_eq!(back[0], rows[0], "{fmt} headers");
            assert!(back.len() >= 3, "{fmt} rows");
        }
    }

    fn multi_sheet_workbook() -> Vec<u8> {
        let mut wb = Workbook::new();
        let a = wb.add_worksheet();
        a.set_name("clients").unwrap();
        a.write(0, 0, "id").unwrap();
        a.write(0, 1, "nom").unwrap();
        a.write(1, 0, "1").unwrap();
        a.write(1, 1, "Ada").unwrap();

        let b = wb.add_worksheet();
        b.set_name("commandes").unwrap();
        b.write(0, 0, "cmd").unwrap();
        b.write(0, 1, "qte").unwrap();
        b.write(1, 0, "C-1").unwrap();
        b.write(1, 1, "3").unwrap();
        b.write(2, 0, "C-2").unwrap();
        b.write(2, 1, "1").unwrap();

        let c = wb.add_worksheet();
        c.set_name("vide").unwrap();
        c.write(0, 0, "col_a").unwrap();
        c.write(0, 1, "col_b").unwrap();

        wb.save_to_buffer().expect("xlsx bytes")
    }

    #[test]
    fn xlsx_list_sheets() {
        let bytes = multi_sheet_workbook();
        let names = list_xlsx_sheets(&bytes).unwrap();
        assert_eq!(names, vec!["clients", "commandes", "vide"]);
    }

    #[test]
    fn xlsx_parse_named_sheets_independently() {
        let bytes = multi_sheet_workbook();
        let clients = parse_tabular(
            &bytes,
            "xlsx",
            &[],
            &TabularOpts {
                sheet: Some("clients".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(clients[0], vec!["id", "nom"]);
        assert_eq!(clients[1], vec!["1", "Ada"]);
        assert_eq!(clients.len(), 2);

        let cmds = parse_tabular(
            &bytes,
            "xlsx",
            &[],
            &TabularOpts {
                sheet: Some("commandes".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(cmds[0], vec!["cmd", "qte"]);
        assert_eq!(cmds.len(), 3);

        let empty = parse_tabular(
            &bytes,
            "xlsx",
            &[],
            &TabularOpts {
                sheet: Some("vide".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(empty[0], vec!["col_a", "col_b"]);
        assert_eq!(empty.len(), 1);
    }

    #[test]
    fn xlsx_unknown_sheet_errors() {
        let bytes = multi_sheet_workbook();
        let err = parse_tabular(
            &bytes,
            "xlsx",
            &[],
            &TabularOpts {
                sheet: Some("inexistante".into()),
                ..Default::default()
            },
        );
        assert!(err.is_err());
    }

    #[test]
    fn xlsx_fixture_campaign_multi_sheets() {
        let bytes =
            include_bytes!("../../tests/campaign/fixtures/multi_sheets_test.xlsx");
        let names = list_xlsx_sheets(bytes).unwrap();
        assert!(names.contains(&"clients".to_string()));
        assert!(names.contains(&"commandes".to_string()));
        assert!(names.contains(&"produits".to_string()));
        assert!(names.len() >= 3);
        let cmds = parse_tabular(
            bytes,
            "xlsx",
            &[],
            &TabularOpts {
                sheet: Some("commandes".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(cmds[0][0], "commande_id");
        assert!(cmds.len() > 1);
    }

    #[test]
    fn xlsx_invalid_errors() {
        let err = parse_tabular(b"not-excel", "xlsx", &[], &TabularOpts::default());
        assert!(err.is_err());
        assert!(list_xlsx_sheets(b"not-excel").is_err());
    }

    #[test]
    fn xml_invalid_errors() {
        let err = parse_tabular(b"<a><b></a>", "xml", &[], &TabularOpts::default());
        assert!(err.is_err());
    }

    #[test]
    fn tsv_roundtrip() {
        let rows = vec![
            vec!["a".into(), "b".into()],
            vec!["1".into(), "2".into()],
        ];
        let bytes = encode_tabular(&rows, "tsv", &[], &TabularOpts::default()).unwrap();
        assert!(String::from_utf8_lossy(&bytes).contains('\t'));
        let back = parse_tabular(&bytes, "tsv", &[], &TabularOpts::default()).unwrap();
        assert_eq!(back, rows);
    }

    #[test]
    fn yaml_roundtrip() {
        let rows = vec![
            vec!["id".into(), "ville".into()],
            vec!["1".into(), "Lyon".into()],
        ];
        let bytes = encode_tabular(&rows, "yaml", &[], &TabularOpts::default()).unwrap();
        let back = parse_tabular(&bytes, "yaml", &[], &TabularOpts::default()).unwrap();
        assert_eq!(back[0], rows[0]);
        assert_eq!(back[1], rows[1]);
    }

    #[test]
    fn toml_roundtrip() {
        let rows = vec![
            vec!["id".into(), "nom".into()],
            vec!["9".into(), "Ada".into()],
        ];
        let bytes = encode_tabular(&rows, "toml", &[], &TabularOpts::default()).unwrap();
        assert!(String::from_utf8_lossy(&bytes).contains("items"));
        let back = parse_tabular(&bytes, "toml", &[], &TabularOpts::default()).unwrap();
        assert_eq!(back[0], rows[0]);
        assert_eq!(back[1], rows[1]);
    }

    #[test]
    fn ini_roundtrip() {
        let rows = vec![
            vec!["section".into(), "host".into(), "port".into()],
            vec!["db".into(), "localhost".into(), "5432".into()],
        ];
        let bytes = encode_tabular(&rows, "ini", &[], &TabularOpts::default()).unwrap();
        let back = parse_tabular(&bytes, "ini", &[], &TabularOpts::default()).unwrap();
        assert_eq!(back[0], rows[0]);
        assert_eq!(back[1], rows[1]);
    }

    #[test]
    fn md_roundtrip() {
        let rows = vec![
            vec!["col".into(), "val".into()],
            vec!["x".into(), "y".into()],
        ];
        let bytes = encode_tabular(&rows, "md", &[], &TabularOpts::default()).unwrap();
        let back = parse_tabular(&bytes, "md", &[], &TabularOpts::default()).unwrap();
        assert_eq!(back[0], rows[0]);
        assert_eq!(back[1], rows[1]);
    }

    #[test]
    fn fixed_roundtrip() {
        let opts = TabularOpts {
            fixed_widths: Some(vec![5, 4]),
            ..Default::default()
        };
        let rows = vec![
            vec!["hello".into(), "ab".into()],
            vec!["world".into(), "cd".into()],
        ];
        let bytes = encode_tabular(&rows, "fixed", &[], &opts).unwrap();
        let back = parse_tabular(&bytes, "fixed", &[], &opts).unwrap();
        assert_eq!(back[0], vec!["hello", "ab"]);
        assert_eq!(back[1], vec!["world", "cd"]);
    }

    #[test]
    fn html_table_parse() {
        let html = br#"<html><body><table>
          <tr><th>A</th><th>B</th></tr>
          <tr><td>1</td><td>2</td></tr>
        </table></body></html>"#;
        let rows = parse_tabular(html, "html", &[], &TabularOpts::default()).unwrap();
        assert_eq!(rows[0], vec!["A", "B"]);
        assert_eq!(rows[1], vec!["1", "2"]);
    }

    #[test]
    fn write_only_formats_rejected() {
        let rows = vec![vec!["a".into()], vec!["1".into()]];
        assert!(encode_tabular(&rows, "xls", &[], &TabularOpts::default()).is_err());
        assert!(encode_tabular(&rows, "ods", &[], &TabularOpts::default()).is_err());
        assert!(encode_tabular(&rows, "html", &[], &TabularOpts::default()).is_err());
    }

    #[test]
    fn avro_roundtrip() {
        let rows = vec![
            vec!["a".into(), "b".into()],
            vec!["1".into(), "2".into()],
        ];
        let bytes = encode_tabular(&rows, "avro", &[], &TabularOpts::default()).unwrap();
        let back = parse_tabular(&bytes, "avro", &[], &TabularOpts::default()).unwrap();
        assert_eq!(back[0], vec!["a", "b"]);
        assert_eq!(back[1], vec!["1", "2"]);
    }

    #[test]
    fn pdf_encode_ok() {
        let rows = vec![
            vec!["col".into()],
            vec!["x".into()],
        ];
        let bytes = encode_tabular(&rows, "pdf", &[], &TabularOpts::default()).unwrap();
        assert!(bytes.starts_with(b"%PDF"));
        assert!(parse_tabular(&bytes, "pdf", &[], &TabularOpts::default()).is_err());
    }
}
