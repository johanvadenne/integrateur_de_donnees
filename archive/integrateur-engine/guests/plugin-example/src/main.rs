//! Plugin transformer d'exemple — interface `transformer/v1`.
//!
//! Contrat (identique aux scripts sandboxés) :
//! - stdin  : JSON `{ "config": { …config du nœud… }, "input": [ …lignes… ] }`
//! - stdout : JSON — tableau des lignes de sortie
//! - stderr + exit(1) : message d'erreur
//!
//! Ce plugin met en majuscules le champ désigné par `config.field`.
//! Compiler : `cargo build --release --target wasm32-wasip1`

use std::io::Read;

use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct Request {
    #[serde(default)]
    config: Value,
    #[serde(default)]
    input: Vec<Value>,
}

fn main() {
    let mut raw = String::new();
    if let Err(e) = std::io::stdin().read_to_string(&mut raw) {
        fail(&format!("lecture stdin : {e}"));
    }
    let request: Request = match serde_json::from_str(&raw) {
        Ok(r) => r,
        Err(e) => fail(&format!("requête invalide : {e}")),
    };

    let field = match request.config.get("field").and_then(Value::as_str) {
        Some(f) => f.to_string(),
        None => fail("config.field requis (champ à mettre en majuscules)"),
    };

    let output: Vec<Value> = request
        .input
        .into_iter()
        .map(|mut row| {
            if let Some(Value::String(s)) = row.get(&field) {
                let upper = s.to_uppercase();
                row[&field] = Value::String(upper);
            }
            row
        })
        .collect();

    println!("{}", Value::Array(output));
}

fn fail(message: &str) -> ! {
    eprintln!("{message}");
    std::process::exit(1);
}
