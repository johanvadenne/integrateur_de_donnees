//! Guest Rust DSL → wasm32-wasip1 — protocole FT-05 / FT-25.

use std::io::Read;

use rust_runtime::{run_filter, run_script, value::Value};
use serde::Deserialize;

#[derive(Deserialize)]
struct Request {
    code: String,
    #[serde(default = "default_mode")]
    mode: String,
    #[serde(default)]
    input: serde_json::Value,
}

fn default_mode() -> String {
    "batch".into()
}

fn main() {
    match run() {
        Ok(json) => println!("{json}"),
        Err(message) => {
            eprintln!("{message}");
            std::process::exit(1);
        }
    }
}

fn run() -> Result<String, String> {
    let mut raw = String::new();
    std::io::stdin()
        .read_to_string(&mut raw)
        .map_err(|e| format!("lecture stdin : {e}"))?;
    let request: Request =
        serde_json::from_str(&raw).map_err(|e| format!("requête invalide : {e}"))?;

    let mode = request.mode.trim().to_ascii_lowercase();
    let input = Value::from_json(&request.input);

    let out = match mode.as_str() {
        "filter" => run_filter(&request.code, input)
            .map_err(|e| format!("erreur expression : {e}"))?,
        "row" | "batch" => run_script(&request.code, &mode, input)
            .map_err(|e| format!("erreur script : {e}"))?,
        other => return Err(format!("mode inconnu : {other}")),
    };

    serde_json::to_string(&out.to_json()).map_err(|e| format!("sérialisation : {e}"))
}
