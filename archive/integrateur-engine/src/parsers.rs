//! Parsers de données natifs (T-058/T-059/T-060) : JSON, CSV, XML, HTML,
//! YAML, TOML. Excel vit dans le connecteur fichiers (format binaire).
//! Parquet/Avro suivront.

use std::collections::HashMap;

use serde_json::{json, Map, Value};

use crate::nodes::{Batch, Outputs};

fn single(rows: Batch) -> Outputs {
    HashMap::from([("output".to_string(), rows)])
}

/// `parser/json` : parse ou sérialise un champ JSON.
/// Config : `{ "mode": "parse"|"stringify", "field": "raw" }`
/// - parse : le champ texte devient la ligne ; un tableau est explosé en lignes
/// - stringify : la ligne entière devient `{ field: "…json…" }`
pub fn json_node(config: &Value, rows: Batch) -> anyhow::Result<Outputs> {
    let mode = config
        .get("mode")
        .and_then(Value::as_str)
        .unwrap_or("parse");
    let field = config.get("field").and_then(Value::as_str).unwrap_or("raw");

    let mut out = Vec::new();
    match mode {
        "parse" => {
            for row in rows {
                let text = row.get(field).and_then(Value::as_str).ok_or_else(|| {
                    anyhow::anyhow!("parser/json : champ « {field} » absent ou non textuel")
                })?;
                let parsed: Value = serde_json::from_str(text)
                    .map_err(|e| anyhow::anyhow!("parser/json : JSON invalide ({e})"))?;
                match parsed {
                    Value::Array(items) => out.extend(items),
                    other => out.push(other),
                }
            }
        }
        "stringify" => {
            for row in rows {
                out.push(json!({ field: row.to_string() }));
            }
        }
        other => anyhow::bail!("parser/json : mode inconnu « {other} »"),
    }
    Ok(single(out))
}

/// `parser/csv` : parse ou sérialise du CSV.
/// Config : `{ "mode": "parse"|"stringify", "field": "raw",
///             "delimiter": ";", "headers": true }`
/// - parse : le champ texte CSV devient des lignes (objets si headers)
/// - stringify : toutes les lignes deviennent une ligne `{ field: "…csv…" }`
pub fn csv_node(config: &Value, rows: Batch) -> anyhow::Result<Outputs> {
    let mode = config
        .get("mode")
        .and_then(Value::as_str)
        .unwrap_or("parse");
    let field = config.get("field").and_then(Value::as_str).unwrap_or("raw");
    let delimiter = config
        .get("delimiter")
        .and_then(Value::as_str)
        .and_then(|s| s.bytes().next())
        .unwrap_or(b',');
    let headers = config
        .get("headers")
        .and_then(Value::as_bool)
        .unwrap_or(true);

    match mode {
        "parse" => {
            let mut out = Vec::new();
            for row in rows {
                let text = row.get(field).and_then(Value::as_str).ok_or_else(|| {
                    anyhow::anyhow!("parser/csv : champ « {field} » absent ou non textuel")
                })?;
                out.extend(parse_csv(text.as_bytes(), delimiter, headers)?);
            }
            Ok(single(out))
        }
        "stringify" => {
            let text = write_csv(&rows, delimiter)?;
            Ok(single(vec![json!({ field: text })]))
        }
        other => anyhow::bail!("parser/csv : mode inconnu « {other} »"),
    }
}

/// Parse du CSV en lignes JSON. Les valeurs restent des chaînes
/// (le typage viendra avec l'inférence de schéma).
pub fn parse_csv(bytes: &[u8], delimiter: u8, headers: bool) -> anyhow::Result<Batch> {
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .has_headers(headers)
        .flexible(true)
        .from_reader(bytes);

    let header_names: Vec<String> = if headers {
        reader
            .headers()
            .map_err(|e| anyhow::anyhow!("parser/csv : en-têtes illisibles ({e})"))?
            .iter()
            .map(String::from)
            .collect()
    } else {
        Vec::new()
    };

    let mut out = Vec::new();
    for record in reader.records() {
        let record = record.map_err(|e| anyhow::anyhow!("parser/csv : ligne invalide ({e})"))?;
        let mut obj = Map::new();
        for (i, value) in record.iter().enumerate() {
            let key = header_names
                .get(i)
                .cloned()
                .unwrap_or_else(|| format!("col_{i}"));
            obj.insert(key, Value::String(value.to_string()));
        }
        out.push(Value::Object(obj));
    }
    Ok(out)
}

/// Sérialise des lignes JSON en CSV. Colonnes = union des clés, ordre
/// de première apparition.
pub fn write_csv(rows: &Batch, delimiter: u8) -> anyhow::Result<String> {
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

    let mut writer = csv::WriterBuilder::new()
        .delimiter(delimiter)
        .from_writer(Vec::new());
    writer
        .write_record(&columns)
        .map_err(|e| anyhow::anyhow!("écriture CSV : {e}"))?;
    for row in rows {
        let record: Vec<String> = columns
            .iter()
            .map(|c| match row.get(c) {
                None | Some(Value::Null) => String::new(),
                Some(Value::String(s)) => s.clone(),
                Some(other) => other.to_string(),
            })
            .collect();
        writer
            .write_record(&record)
            .map_err(|e| anyhow::anyhow!("écriture CSV : {e}"))?;
    }
    let bytes = writer
        .into_inner()
        .map_err(|e| anyhow::anyhow!("écriture CSV : {e}"))?;
    String::from_utf8(bytes).map_err(|e| anyhow::anyhow!("CSV non UTF-8 : {e}"))
}

/// `parser/xml` (T-059) : XML → JSON générique.
/// Config : `{ "field": "raw" }` — chaque ligne devient l'objet du document.
/// Conventions : attributs préfixés `@`, texte mixte sous `#text`,
/// éléments répétés → tableaux. Chaîner `control/foreach` pour exploser.
pub fn xml_node(config: &Value, rows: Batch) -> anyhow::Result<Outputs> {
    let field = config.get("field").and_then(Value::as_str).unwrap_or("raw");
    let mut out = Vec::new();
    for row in rows {
        let text = row.get(field).and_then(Value::as_str).ok_or_else(|| {
            anyhow::anyhow!("parser/xml : champ « {field} » absent ou non textuel")
        })?;
        out.push(xml_to_json(text)?);
    }
    Ok(single(out))
}

fn xml_to_json(text: &str) -> anyhow::Result<Value> {
    use quick_xml::events::Event;

    let mut reader = quick_xml::Reader::from_str(text);
    reader.config_mut().trim_text(true);

    // Pile : (nom de l'élément, contenu accumulé, texte accumulé)
    let mut stack: Vec<(String, Map<String, Value>, String)> = Vec::new();
    let mut root: Option<(String, Value)> = None;

    let push_child = |stack: &mut Vec<(String, Map<String, Value>, String)>,
                      root: &mut Option<(String, Value)>,
                      name: String,
                      value: Value| {
        match stack.last_mut() {
            Some((_, parent, _)) => match parent.get_mut(&name) {
                // élément répété → tableau
                Some(Value::Array(items)) => items.push(value),
                Some(existing) => {
                    let first = existing.take();
                    parent.insert(name, Value::Array(vec![first, value]));
                }
                None => {
                    parent.insert(name, value);
                }
            },
            None => *root = Some((name, value)),
        }
    };

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                let map = read_attributes(&e, reader.decoder())?;
                stack.push((name, map, String::new()));
            }
            Ok(Event::Empty(e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                let map = read_attributes(&e, reader.decoder())?;
                let value = if map.is_empty() {
                    Value::Null
                } else {
                    Value::Object(map)
                };
                push_child(&mut stack, &mut root, name, value);
            }
            Ok(Event::Text(t)) => {
                let text = t
                    .xml_content()
                    .map_err(|e| anyhow::anyhow!("texte XML : {e}"))?;
                if let Some((_, _, acc)) = stack.last_mut() {
                    acc.push_str(&text);
                }
            }
            Ok(Event::CData(t)) => {
                if let Some((_, _, acc)) = stack.last_mut() {
                    acc.push_str(&String::from_utf8_lossy(&t));
                }
            }
            Ok(Event::End(_)) => {
                let (name, mut map, text) = stack.pop().expect("balise fermante orpheline");
                let text = text.trim().to_string();
                let value = if map.is_empty() && !text.is_empty() {
                    Value::String(text)
                } else if map.is_empty() {
                    Value::Null
                } else {
                    if !text.is_empty() {
                        map.insert("#text".to_string(), Value::String(text));
                    }
                    Value::Object(map)
                };
                push_child(&mut stack, &mut root, name, value);
            }
            Ok(Event::Eof) => break,
            Ok(_) => {} // déclaration, commentaires, PI…
            Err(e) => anyhow::bail!("XML invalide : {e}"),
        }
    }

    let (name, value) = root.ok_or_else(|| anyhow::anyhow!("document XML vide"))?;
    Ok(json!({ name: value }))
}

fn read_attributes(
    element: &quick_xml::events::BytesStart,
    decoder: quick_xml::encoding::Decoder,
) -> anyhow::Result<Map<String, Value>> {
    let mut map = Map::new();
    for attr in element.attributes() {
        let attr = attr.map_err(|e| anyhow::anyhow!("attribut XML : {e}"))?;
        let key = format!("@{}", String::from_utf8_lossy(attr.key.as_ref()));
        let value = attr
            .decode_and_unescape_value(decoder)
            .map_err(|e| anyhow::anyhow!("valeur d'attribut : {e}"))?;
        map.insert(key, Value::String(value.into_owned()));
    }
    Ok(map)
}

/// `parser/html` (T-059) : extraction par sélecteurs CSS.
/// Config : `{ "field": "raw", "selectors": {
///   "titre":  { "selector": "h1" },
///   "liens":  { "selector": "a", "attr": "href", "all": true }
/// } }` — chaque ligne HTML devient une ligne extraite.
pub fn html_node(config: &Value, rows: Batch) -> anyhow::Result<Outputs> {
    let field = config.get("field").and_then(Value::as_str).unwrap_or("raw");
    let selectors = config
        .get("selectors")
        .and_then(Value::as_object)
        .ok_or_else(|| anyhow::anyhow!("parser/html : config.selectors requis"))?;

    // Compile les sélecteurs une seule fois
    let mut compiled = Vec::new();
    for (name, def) in selectors {
        let css = def
            .get("selector")
            .and_then(Value::as_str)
            .ok_or_else(|| anyhow::anyhow!("parser/html : selectors.{name}.selector requis"))?;
        let selector = scraper::Selector::parse(css)
            .map_err(|e| anyhow::anyhow!("sélecteur CSS invalide « {css} » : {e}"))?;
        let attr = def.get("attr").and_then(Value::as_str).map(String::from);
        let all = def.get("all").and_then(Value::as_bool).unwrap_or(false);
        compiled.push((name.clone(), selector, attr, all));
    }

    let extract = |element: scraper::ElementRef, attr: &Option<String>| -> Value {
        match attr {
            Some(a) => element
                .value()
                .attr(a)
                .map(|v| Value::String(v.to_string()))
                .unwrap_or(Value::Null),
            None => Value::String(element.text().collect::<String>().trim().to_string()),
        }
    };

    let mut out = Vec::new();
    for row in rows {
        let text = row.get(field).and_then(Value::as_str).ok_or_else(|| {
            anyhow::anyhow!("parser/html : champ « {field} » absent ou non textuel")
        })?;
        let document = scraper::Html::parse_document(text);
        let mut obj = Map::new();
        for (name, selector, attr, all) in &compiled {
            let value = if *all {
                Value::Array(
                    document
                        .select(selector)
                        .map(|e| extract(e, attr))
                        .collect(),
                )
            } else {
                document
                    .select(selector)
                    .next()
                    .map(|e| extract(e, attr))
                    .unwrap_or(Value::Null)
            };
            obj.insert(name.clone(), value);
        }
        out.push(Value::Object(obj));
    }
    Ok(single(out))
}

/// `parser/yaml` (T-060) : parse ou sérialise du YAML.
/// Config : `{ "mode": "parse"|"stringify", "field": "raw" }`
pub fn yaml_node(config: &Value, rows: Batch) -> anyhow::Result<Outputs> {
    let mode = config
        .get("mode")
        .and_then(Value::as_str)
        .unwrap_or("parse");
    let field = config.get("field").and_then(Value::as_str).unwrap_or("raw");

    match mode {
        "parse" => {
            let mut out = Vec::new();
            for row in rows {
                let text = row.get(field).and_then(Value::as_str).ok_or_else(|| {
                    anyhow::anyhow!("parser/yaml : champ « {field} » absent ou non textuel")
                })?;
                let parsed: Value = serde_yaml::from_str(text)
                    .map_err(|e| anyhow::anyhow!("YAML invalide : {e}"))?;
                match parsed {
                    Value::Array(items) => out.extend(items),
                    other => out.push(other),
                }
            }
            Ok(single(out))
        }
        "stringify" => {
            let text = serde_yaml::to_string(&Value::Array(rows))
                .map_err(|e| anyhow::anyhow!("sérialisation YAML : {e}"))?;
            Ok(single(vec![json!({ field: text })]))
        }
        other => anyhow::bail!("parser/yaml : mode inconnu « {other} »"),
    }
}

/// `parser/toml` (T-060) : parse du TOML (la sérialisation n'a pas de sens
/// pour des lignes de données arbitraires — non supportée en v1).
/// Config : `{ "field": "raw" }`
pub fn toml_node(config: &Value, rows: Batch) -> anyhow::Result<Outputs> {
    let field = config.get("field").and_then(Value::as_str).unwrap_or("raw");
    let mut out = Vec::new();
    for row in rows {
        let text = row.get(field).and_then(Value::as_str).ok_or_else(|| {
            anyhow::anyhow!("parser/toml : champ « {field} » absent ou non textuel")
        })?;
        let parsed: toml::Value =
            toml::from_str(text).map_err(|e| anyhow::anyhow!("TOML invalide : {e}"))?;
        out.push(toml_to_json(parsed));
    }
    Ok(single(out))
}

fn toml_to_json(value: toml::Value) -> Value {
    match value {
        toml::Value::String(s) => Value::String(s),
        toml::Value::Integer(i) => json!(i),
        toml::Value::Float(f) => json!(f),
        toml::Value::Boolean(b) => Value::Bool(b),
        toml::Value::Datetime(d) => Value::String(d.to_string()),
        toml::Value::Array(items) => Value::Array(items.into_iter().map(toml_to_json).collect()),
        toml::Value::Table(table) => Value::Object(
            table
                .into_iter()
                .map(|(k, v)| (k, toml_to_json(v)))
                .collect(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_parse_and_explode() {
        let out = json_node(
            &json!({ "mode": "parse" }),
            vec![json!({ "raw": "[{\"a\":1},{\"a\":2}]" })],
        )
        .unwrap();
        assert_eq!(out["output"].len(), 2);
        assert_eq!(out["output"][0]["a"], 1);
    }

    #[test]
    fn json_stringify() {
        let out = json_node(
            &json!({ "mode": "stringify", "field": "payload" }),
            vec![json!({ "a": 1 })],
        )
        .unwrap();
        assert_eq!(out["output"][0]["payload"], "{\"a\":1}");
    }

    #[test]
    fn csv_parse_with_headers_and_delimiter() {
        let out = csv_node(
            &json!({ "delimiter": ";" }),
            vec![json!({ "raw": "name;age\nAda;36\nTim;12" })],
        )
        .unwrap();
        assert_eq!(out["output"].len(), 2);
        assert_eq!(out["output"][0], json!({ "name": "Ada", "age": "36" }));
    }

    #[test]
    fn csv_round_trip() {
        let rows = vec![json!({ "a": "1", "b": "x" }), json!({ "a": "2", "b": "y" })];
        let text = write_csv(&rows, b',').unwrap();
        let back = parse_csv(text.as_bytes(), b',', true).unwrap();
        assert_eq!(back, rows);
    }

    #[test]
    fn csv_without_headers() {
        let out = parse_csv(b"1,2\n3,4", b',', false).unwrap();
        assert_eq!(out[0], json!({ "col_0": "1", "col_1": "2" }));
    }

    #[test]
    fn xml_generic_conversion() {
        let xml = r#"<catalogue version="2">
            <produit ref="a1"><nom>Stylo</nom><prix>1.20</prix></produit>
            <produit ref="b2"><nom>Cahier</nom><prix>2.50</prix></produit>
            <vide/>
        </catalogue>"#;
        let out = xml_node(&json!({}), vec![json!({ "raw": xml })]).unwrap();
        let doc = &out["output"][0]["catalogue"];
        assert_eq!(doc["@version"], "2");
        let produits = doc["produit"]
            .as_array()
            .expect("éléments répétés → tableau");
        assert_eq!(produits.len(), 2);
        assert_eq!(produits[0]["@ref"], "a1");
        assert_eq!(produits[0]["nom"], "Stylo");
        assert_eq!(doc["vide"], Value::Null);
    }

    #[test]
    fn xml_invalid_fails() {
        assert!(xml_node(&json!({}), vec![json!({ "raw": "<a><b></a>" })]).is_err());
    }

    #[test]
    fn html_selectors() {
        let html = r#"<html><body>
            <h1> Titre principal </h1>
            <a href="/un">Un</a><a href="/deux">Deux</a>
        </body></html>"#;
        let out = html_node(
            &json!({ "selectors": {
                "titre": { "selector": "h1" },
                "liens": { "selector": "a", "attr": "href", "all": true },
                "absent": { "selector": ".nexiste-pas" }
            }}),
            vec![json!({ "raw": html })],
        )
        .unwrap();
        let row = &out["output"][0];
        assert_eq!(row["titre"], "Titre principal");
        assert_eq!(row["liens"], json!(["/un", "/deux"]));
        assert_eq!(row["absent"], Value::Null);
    }

    #[test]
    fn yaml_parse_and_stringify() {
        let out = yaml_node(
            &json!({}),
            vec![json!({ "raw": "- nom: Ada\n  age: 36\n- nom: Tim\n  age: 12\n" })],
        )
        .unwrap();
        assert_eq!(out["output"].len(), 2);
        assert_eq!(out["output"][0]["nom"], "Ada");
        assert_eq!(out["output"][0]["age"], 36);

        let text = yaml_node(
            &json!({ "mode": "stringify", "field": "yaml" }),
            vec![json!({ "a": 1 })],
        )
        .unwrap();
        assert!(text["output"][0]["yaml"].as_str().unwrap().contains("a: 1"));
    }

    #[test]
    fn toml_parse() {
        let out = toml_node(
            &json!({}),
            vec![json!({ "raw": "titre = \"Config\"\n[serveur]\nport = 8080\nactif = true" })],
        )
        .unwrap();
        let row = &out["output"][0];
        assert_eq!(row["titre"], "Config");
        assert_eq!(row["serveur"]["port"], 8080);
        assert_eq!(row["serveur"]["actif"], true);
    }
}
