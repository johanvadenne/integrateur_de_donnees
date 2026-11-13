//! Interpréteur DSL Rust-like (FT-25) — pas de rustc.

pub mod ast;
pub mod eval;
pub mod lex;
pub mod parse;
pub mod value;

use eval::Env;
use lex::tokenize;
use parse::Parser;
use value::Value;

/// Mode filtre : évalue une expression (ou un programme avec `return`) → booléen JSON.
pub fn run_filter(code: &str, input: Value) -> Result<Value, String> {
    let mut env = Env::new();
    env.bind_root("row", input.clone());
    env.bind_root("input", input);

    if let Ok(tokens) = tokenize(code) {
        let mut parser = Parser::new(tokens);
        if let Ok(expr) = parser.parse_expression_only() {
            return Ok(Value::Bool(eval::eval_expression(&expr, &mut env)?.as_bool()));
        }
    }

    let tokens = tokenize(code)?;
    let mut parser = Parser::new(tokens);
    let stmts = parser.parse_program()?;
    if stmts.is_empty() {
        return Err("expression vide".into());
    }
    Ok(Value::Bool(
        eval::eval_program(&stmts, &mut env)?.as_bool(),
    ))
}

/// Mode row/batch : programme ; valeur de `return` (ou dernière expression).
pub fn run_script(code: &str, mode: &str, input: Value) -> Result<Value, String> {
    let mut env = Env::new();
    match mode {
        "row" => {
            env.bind_root("row", input.clone());
            env.bind_root("input", input);
        }
        "batch" => {
            env.bind_root("rows", input.clone());
            env.bind_root("input", input);
        }
        other => return Err(format!("mode inconnu : {other}")),
    }

    // Forme courte : expression seule (ex. `{ ...row, "x": 1 }`)
    let tokens = tokenize(code)?;
    let mut expr_parser = Parser::new(tokens);
    if let Ok(expr) = expr_parser.parse_expression_only() {
        return eval::eval_expression(&expr, &mut env);
    }

    let tokens = tokenize(code)?;
    let mut parser = Parser::new(tokens);
    let stmts = parser.parse_program()?;
    if stmts.is_empty() {
        return Err("script vide".into());
    }
    eval::eval_program(&stmts, &mut env)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn filter_compare_string_number() {
        let row = Value::from_json(&json!({"n": "3"}));
        let out = run_filter("row.n > 1", row).unwrap();
        assert_eq!(out, Value::Bool(true));
    }

    #[test]
    fn filter_if_else() {
        let row = Value::from_json(&json!({"statut": "OK"}));
        let out = run_filter(
            r#"if row.statut == "OK" { true } else { false }"#,
            row,
        )
        .unwrap();
        assert_eq!(out, Value::Bool(true));
    }

    #[test]
    fn script_row_spread() {
        let row = Value::from_json(&json!({"a": "1"}));
        let out = run_script(r#"{ ...row, "b": 2 }"#, "row", row).unwrap();
        let obj = match out {
            Value::Object(m) => m,
            other => panic!("{other:?}"),
        };
        assert_eq!(obj.get("a"), Some(&Value::Str("1".into())));
        assert_eq!(obj.get("b"), Some(&Value::Num(2.0)));
    }

    #[test]
    fn script_batch_return() {
        let rows = Value::from_json(&json!([{"a": "1"}, {"a": "2"}]));
        let out = run_script("return rows;", "batch", rows).unwrap();
        assert!(matches!(out, Value::Array(a) if a.len() == 2));
    }

    #[test]
    fn syntax_error() {
        let row = Value::from_json(&json!({}));
        let err = run_filter("row.n >>>", row).unwrap_err();
        assert!(!err.is_empty());
    }
}
