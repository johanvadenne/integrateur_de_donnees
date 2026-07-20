//! Nœuds de transformation (T-050 → T-055). Mode batch.

use std::collections::{BTreeMap, HashMap};

use serde_json::{json, Map, Value};

use crate::expr;
use crate::nodes::{Batch, Outputs};

fn single(rows: Batch) -> Outputs {
    HashMap::from([("output".to_string(), rows)])
}

/// `transform/filter` (T-050) : garde les lignes qui satisfont la condition.
/// Config : `{ "condition": "row.age >= 18" }`
pub fn filter(config: &Value, rows: Batch) -> anyhow::Result<Outputs> {
    let condition = config
        .get("condition")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow::anyhow!("transform/filter : config.condition requise"))?;
    let mut kept = Vec::new();
    for row in rows {
        if expr::eval(condition, &row)? {
            kept.push(row);
        }
    }
    Ok(single(kept))
}

/// `transform/map` (T-051) : opérations appliquées à chaque ligne, dans l'ordre.
/// Config : `{ "operations": [
///   { "op": "rename", "from": "a", "to": "b" },
///   { "op": "set", "field": "x", "value": 42 },          // littéral
///   { "op": "set", "field": "y", "expr": "row.a" },      // calculé
///   { "op": "drop", "field": "a" },
///   { "op": "keep", "fields": ["x", "y"] }
/// ] }`
pub fn map(config: &Value, rows: Batch) -> anyhow::Result<Outputs> {
    let operations = config
        .get("operations")
        .and_then(Value::as_array)
        .ok_or_else(|| anyhow::anyhow!("transform/map : config.operations (tableau) requis"))?;

    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let mut obj = match row {
            Value::Object(m) => m,
            other => Map::from_iter([("value".to_string(), other)]),
        };
        for (i, operation) in operations.iter().enumerate() {
            let op = operation.get("op").and_then(Value::as_str).unwrap_or("");
            match op {
                "rename" => {
                    let from = required_str(operation, "from", i)?;
                    let to = required_str(operation, "to", i)?;
                    if let Some(v) = obj.remove(from) {
                        obj.insert(to.to_string(), v);
                    }
                }
                "set" => {
                    let field = required_str(operation, "field", i)?;
                    let value = if let Some(e) = operation.get("expr").and_then(Value::as_str) {
                        expr::eval_value(e, &Value::Object(obj.clone()))?
                    } else {
                        operation
                            .get("value")
                            .cloned()
                            .ok_or_else(|| anyhow::anyhow!("map[{i}] set : value ou expr requis"))?
                    };
                    obj.insert(field.to_string(), value);
                }
                "drop" => {
                    obj.remove(required_str(operation, "field", i)?);
                }
                "keep" => {
                    let fields: Vec<&str> = operation
                        .get("fields")
                        .and_then(Value::as_array)
                        .map(|a| a.iter().filter_map(Value::as_str).collect())
                        .ok_or_else(|| anyhow::anyhow!("map[{i}] keep : fields requis"))?;
                    obj.retain(|k, _| fields.contains(&k.as_str()));
                }
                other => anyhow::bail!("map[{i}] : opération inconnue « {other} »"),
            }
        }
        out.push(Value::Object(obj));
    }
    Ok(single(out))
}

/// `transform/join` (T-052) : fusionne les ports `left` et `right`.
/// Config : `{ "mode": "join", "join_type": "inner|left|outer",
///             "left_key": "id", "right_key": "user_id" }`
/// ou `{ "mode": "union" }` (concaténation).
pub fn join(config: &Value, inputs: &HashMap<String, Batch>) -> anyhow::Result<Outputs> {
    let mode = config.get("mode").and_then(Value::as_str).unwrap_or("join");
    let left = inputs.get("left").cloned().unwrap_or_default();
    let right = inputs.get("right").cloned().unwrap_or_default();

    if mode == "union" {
        let mut all = left;
        all.extend(right);
        return Ok(single(all));
    }

    let join_type = config
        .get("join_type")
        .and_then(Value::as_str)
        .unwrap_or("inner");
    let left_key = config
        .get("left_key")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow::anyhow!("transform/join : config.left_key requis"))?;
    let right_key = config
        .get("right_key")
        .and_then(Value::as_str)
        .unwrap_or(left_key);

    // Index du côté droit par clé stringifiée
    let mut right_index: HashMap<String, Vec<&Value>> = HashMap::new();
    for row in &right {
        if let Some(k) = row.get(right_key) {
            right_index.entry(key_string(k)).or_default().push(row);
        }
    }

    let mut out = Vec::new();
    let mut matched_right: Vec<bool> = vec![false; right.len()];
    for lrow in &left {
        let key = lrow.get(left_key).map(key_string);
        let matches = key.as_ref().and_then(|k| right_index.get(k));
        match matches {
            Some(rrows) => {
                for rrow in rrows {
                    // marque le droit comme apparié (pour outer)
                    if let Some(pos) = right.iter().position(|r| std::ptr::eq(r, *rrow)) {
                        matched_right[pos] = true;
                    }
                    out.push(merge_rows(lrow, rrow));
                }
            }
            None => {
                if join_type == "left" || join_type == "outer" {
                    out.push(lrow.clone());
                }
            }
        }
    }
    if join_type == "outer" {
        for (i, rrow) in right.iter().enumerate() {
            if !matched_right[i] {
                out.push(rrow.clone());
            }
        }
    }
    Ok(single(out))
}

/// `transform/aggregate` (T-053) : group by + count/sum/avg/min/max.
/// Config : `{ "group_by": ["dept"], "aggregations": [
///   { "op": "count", "as": "n" },
///   { "op": "sum", "field": "salaire", "as": "total" }
/// ] }`
pub fn aggregate(config: &Value, rows: Batch) -> anyhow::Result<Outputs> {
    let group_by: Vec<&str> = config
        .get("group_by")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let aggregations = config
        .get("aggregations")
        .and_then(Value::as_array)
        .ok_or_else(|| anyhow::anyhow!("transform/aggregate : config.aggregations requis"))?;

    // BTreeMap pour une sortie déterministe
    let mut groups: BTreeMap<String, (Map<String, Value>, Vec<Value>)> = BTreeMap::new();
    for row in rows {
        let key: String = group_by
            .iter()
            .map(|f| row.get(*f).map(key_string).unwrap_or_default())
            .collect::<Vec<_>>()
            .join("\u{1f}");
        let entry = groups.entry(key).or_insert_with(|| {
            let mut keys = Map::new();
            for f in &group_by {
                keys.insert(f.to_string(), row.get(*f).cloned().unwrap_or(Value::Null));
            }
            (keys, Vec::new())
        });
        entry.1.push(row);
    }

    let mut out = Vec::new();
    for (_, (mut obj, members)) in groups {
        for (i, agg) in aggregations.iter().enumerate() {
            let op = agg.get("op").and_then(Value::as_str).unwrap_or("");
            let field = agg.get("field").and_then(Value::as_str);
            let default_name = if let Some(f) = field {
                format!("{op}_{f}")
            } else {
                op.to_string()
            };
            let name = agg
                .get("as")
                .and_then(Value::as_str)
                .map(String::from)
                .unwrap_or(default_name);

            let numbers = || -> Vec<f64> {
                members
                    .iter()
                    .filter_map(|r| field.and_then(|f| r.get(f)).and_then(Value::as_f64))
                    .collect()
            };
            let value = match op {
                "count" => json!(members.len()),
                "sum" => json!(numbers().iter().sum::<f64>()),
                "avg" => {
                    let n = numbers();
                    if n.is_empty() {
                        Value::Null
                    } else {
                        json!(n.iter().sum::<f64>() / n.len() as f64)
                    }
                }
                "min" => numbers()
                    .into_iter()
                    .fold(None::<f64>, |acc, v| Some(acc.map_or(v, |a| a.min(v))))
                    .map(|v| json!(v))
                    .unwrap_or(Value::Null),
                "max" => numbers()
                    .into_iter()
                    .fold(None::<f64>, |acc, v| Some(acc.map_or(v, |a| a.max(v))))
                    .map(|v| json!(v))
                    .unwrap_or(Value::Null),
                other => anyhow::bail!("aggregate[{i}] : op inconnue « {other} »"),
            };
            obj.insert(name, value);
        }
        out.push(Value::Object(obj));
    }
    Ok(single(out))
}

/// `transform/sort` (T-054) : tri multi-champs.
/// Config : `{ "by": [{ "field": "age", "order": "desc" }] }`
pub fn sort(config: &Value, mut rows: Batch) -> anyhow::Result<Outputs> {
    let by: Vec<(String, bool)> = config
        .get("by")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|s| {
                    let field = s.get("field").and_then(Value::as_str)?.to_string();
                    let desc = s.get("order").and_then(Value::as_str) == Some("desc");
                    Some((field, desc))
                })
                .collect()
        })
        .filter(|v: &Vec<_>| !v.is_empty())
        .ok_or_else(|| anyhow::anyhow!("transform/sort : config.by requis"))?;

    rows.sort_by(|a, b| {
        for (field, desc) in &by {
            let ord = compare_values(a.get(field), b.get(field));
            if ord != std::cmp::Ordering::Equal {
                return if *desc { ord.reverse() } else { ord };
            }
        }
        std::cmp::Ordering::Equal
    });
    Ok(single(rows))
}

/// `transform/deduplicate` (T-055) : supprime les doublons sur des clés.
/// Config : `{ "keys": ["email"], "keep": "first|last" }`
pub fn deduplicate(config: &Value, rows: Batch) -> anyhow::Result<Outputs> {
    let keys: Vec<&str> = config
        .get("keys")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .filter(|v: &Vec<_>| !v.is_empty())
        .ok_or_else(|| anyhow::anyhow!("transform/deduplicate : config.keys requis"))?;
    let keep_last = config.get("keep").and_then(Value::as_str) == Some("last");

    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut out: Vec<Value> = Vec::new();
    for row in rows {
        let key: String = keys
            .iter()
            .map(|f| row.get(*f).map(key_string).unwrap_or_default())
            .collect::<Vec<_>>()
            .join("\u{1f}");
        match seen.get(&key) {
            Some(&idx) if keep_last => out[idx] = row,
            Some(_) => {}
            None => {
                seen.insert(key, out.len());
                out.push(row);
            }
        }
    }
    Ok(single(out))
}

// ---------------------------------------------------------------------------

fn required_str<'a>(op: &'a Value, key: &str, i: usize) -> anyhow::Result<&'a str> {
    op.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow::anyhow!("map[{i}] : champ « {key} » requis"))
}

fn key_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn merge_rows(left: &Value, right: &Value) -> Value {
    let mut merged = left.as_object().cloned().unwrap_or_default();
    if let Some(robj) = right.as_object() {
        for (k, v) in robj {
            merged.entry(k.clone()).or_insert_with(|| v.clone());
        }
    }
    Value::Object(merged)
}

fn compare_values(a: Option<&Value>, b: Option<&Value>) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    match (a, b) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Less,
        (Some(_), None) => Ordering::Greater,
        (Some(a), Some(b)) => {
            // même coercition numérique que l'évaluateur (données CSV)
            let num = |v: &Value| {
                v.as_f64()
                    .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
            };
            match (num(a), num(b)) {
                (Some(x), Some(y)) => x.partial_cmp(&y).unwrap_or(Ordering::Equal),
                _ => key_string(a).cmp(&key_string(b)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(v: Value) -> Batch {
        v.as_array().unwrap().clone()
    }

    #[test]
    fn filter_keeps_matching() {
        let out = filter(
            &json!({ "condition": "row.age >= 18" }),
            rows(json!([{ "age": 20 }, { "age": 10 }])),
        )
        .unwrap();
        assert_eq!(out["output"].len(), 1);
    }

    #[test]
    fn map_pipeline_of_operations() {
        let out = map(
            &json!({ "operations": [
                { "op": "rename", "from": "prenom", "to": "name" },
                { "op": "set", "field": "adulte", "expr": "row.age >= 18" },
                { "op": "drop", "field": "age" },
                { "op": "keep", "fields": ["name", "adulte"] }
            ]}),
            rows(json!([{ "prenom": "Ada", "age": 36, "autre": 1 }])),
        )
        .unwrap();
        assert_eq!(out["output"][0], json!({ "name": "Ada", "adulte": true }));
    }

    #[test]
    fn join_inner_left_outer() {
        let inputs = HashMap::from([
            (
                "left".to_string(),
                rows(json!([{ "id": 1, "n": "a" }, { "id": 2, "n": "b" }])),
            ),
            (
                "right".to_string(),
                rows(json!([{ "id": 1, "x": 10 }, { "id": 3, "x": 30 }])),
            ),
        ]);
        let inner = join(&json!({ "left_key": "id" }), &inputs).unwrap();
        assert_eq!(inner["output"].len(), 1);
        assert_eq!(inner["output"][0]["x"], 10);

        let left = join(&json!({ "left_key": "id", "join_type": "left" }), &inputs).unwrap();
        assert_eq!(left["output"].len(), 2);

        let outer = join(&json!({ "left_key": "id", "join_type": "outer" }), &inputs).unwrap();
        assert_eq!(outer["output"].len(), 3);

        let union = join(&json!({ "mode": "union" }), &inputs).unwrap();
        assert_eq!(union["output"].len(), 4);
    }

    #[test]
    fn aggregate_group_by() {
        let out = aggregate(
            &json!({ "group_by": ["dept"], "aggregations": [
                { "op": "count", "as": "n" },
                { "op": "sum", "field": "sal", "as": "total" },
                { "op": "avg", "field": "sal" },
                { "op": "max", "field": "sal" }
            ]}),
            rows(json!([
                { "dept": "it", "sal": 100 },
                { "dept": "it", "sal": 200 },
                { "dept": "rh", "sal": 50 }
            ])),
        )
        .unwrap();
        let output = &out["output"];
        assert_eq!(output.len(), 2);
        let it = output.iter().find(|r| r["dept"] == "it").unwrap();
        assert_eq!(it["n"], 2);
        assert_eq!(it["total"], 300.0);
        assert_eq!(it["avg_sal"], 150.0);
        assert_eq!(it["max_sal"], 200.0);
    }

    #[test]
    fn sort_multi_fields() {
        let out = sort(
            &json!({ "by": [{ "field": "a" }, { "field": "b", "order": "desc" }] }),
            rows(json!([
                { "a": 2, "b": 1 }, { "a": 1, "b": 1 }, { "a": 1, "b": 9 }
            ])),
        )
        .unwrap();
        assert_eq!(
            out["output"],
            rows(json!([
                { "a": 1, "b": 9 }, { "a": 1, "b": 1 }, { "a": 2, "b": 1 }
            ]))
        );
    }

    #[test]
    fn dedupe_first_and_last() {
        let data = json!([
            { "email": "a@x.fr", "v": 1 },
            { "email": "a@x.fr", "v": 2 },
            { "email": "b@x.fr", "v": 3 }
        ]);
        let first = deduplicate(&json!({ "keys": ["email"] }), rows(data.clone())).unwrap();
        assert_eq!(first["output"].len(), 2);
        assert_eq!(first["output"][0]["v"], 1);

        let last = deduplicate(&json!({ "keys": ["email"], "keep": "last" }), rows(data)).unwrap();
        assert_eq!(last["output"][0]["v"], 2);
    }
}
