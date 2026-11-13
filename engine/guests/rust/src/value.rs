//! Valeurs runtime du DSL Rust-like (FT-25).

use std::collections::HashMap;

use serde_json::{Map as JsonMap, Number, Value as Json};

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Array(Vec<Value>),
    Object(HashMap<String, Value>),
}

impl Value {
    pub fn from_json(j: &Json) -> Self {
        match j {
            Json::Null => Value::Null,
            Json::Bool(b) => Value::Bool(*b),
            Json::Number(n) => Value::Num(n.as_f64().unwrap_or(0.0)),
            Json::String(s) => Value::Str(s.clone()),
            Json::Array(a) => Value::Array(a.iter().map(Value::from_json).collect()),
            Json::Object(o) => {
                let mut m = HashMap::new();
                for (k, v) in o {
                    m.insert(k.clone(), Value::from_json(v));
                }
                Value::Object(m)
            }
        }
    }

    pub fn to_json(&self) -> Json {
        match self {
            Value::Null => Json::Null,
            Value::Bool(b) => Json::Bool(*b),
            Value::Num(n) => {
                if n.is_finite() && n.fract() == 0.0 && n.abs() < 1e15 {
                    Json::Number(Number::from(*n as i64))
                } else if let Some(num) = Number::from_f64(*n) {
                    Json::Number(num)
                } else {
                    Json::Null
                }
            }
            Value::Str(s) => Json::String(s.clone()),
            Value::Array(a) => Json::Array(a.iter().map(Value::to_json).collect()),
            Value::Object(o) => {
                let mut m = JsonMap::new();
                for (k, v) in o {
                    m.insert(k.clone(), v.to_json());
                }
                Json::Object(m)
            }
        }
    }

    pub fn as_bool(&self) -> bool {
        match self {
            Value::Null => false,
            Value::Bool(b) => *b,
            Value::Num(n) => *n != 0.0 && !n.is_nan(),
            Value::Str(s) => !s.is_empty() && s != "0" && s != "false",
            Value::Array(a) => !a.is_empty(),
            Value::Object(o) => !o.is_empty(),
        }
    }

    pub fn as_num(&self) -> Option<f64> {
        match self {
            Value::Num(n) => Some(*n),
            Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
            Value::Str(s) => s.trim().parse().ok(),
            Value::Null => None,
            _ => None,
        }
    }

    pub fn as_str(&self) -> String {
        match self {
            Value::Null => String::new(),
            Value::Bool(b) => b.to_string(),
            Value::Num(n) => {
                if n.fract() == 0.0 && n.abs() < 1e15 {
                    format!("{}", *n as i64)
                } else {
                    n.to_string()
                }
            }
            Value::Str(s) => s.clone(),
            Value::Array(_) | Value::Object(_) => self.to_json().to_string(),
        }
    }

    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Null => "null",
            Value::Bool(_) => "bool",
            Value::Num(_) => "number",
            Value::Str(_) => "string",
            Value::Array(_) => "array",
            Value::Object(_) => "object",
        }
    }

    pub fn get_index(&self, index: &Value) -> Result<Value, String> {
        match self {
            Value::Array(a) => {
                let i = index
                    .as_num()
                    .ok_or_else(|| "index tableau non numérique".to_string())?
                    as isize;
                if i < 0 || i as usize >= a.len() {
                    Ok(Value::Null)
                } else {
                    Ok(a[i as usize].clone())
                }
            }
            Value::Object(o) => {
                let key = index.as_str();
                Ok(o.get(&key).cloned().unwrap_or(Value::Null))
            }
            other => Err(format!("indexation impossible sur {}", other.type_name())),
        }
    }

    pub fn get_field(&self, name: &str) -> Result<Value, String> {
        match self {
            Value::Object(o) => Ok(o.get(name).cloned().unwrap_or(Value::Null)),
            other => Err(format!(
                "accès champ « {name} » impossible sur {}",
                other.type_name()
            )),
        }
    }
}
