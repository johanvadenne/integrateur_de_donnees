//! Runtime JavaScript sandboxé (T-056).
//!
//! Protocole WASI :
//! - stdin  : JSON `{ "code": "…", "input": [ …lignes… ] }`
//! - stdout : JSON — valeur de complétion du script (undefined → null)
//! - stderr + exit(1) : message d'erreur (syntaxe ou runtime)
//!
//! Le script voit la variable globale `input` (tableau des lignes) et sa
//! dernière expression est la sortie. Aucun accès fichier/réseau : le module
//! tourne dans Wasmtime sans capability WASI autre que stdio.

use std::io::Read;

use boa_engine::{Context, Source};
use serde::Deserialize;

#[derive(Deserialize)]
struct Request {
    code: String,
    #[serde(default)]
    input: serde_json::Value,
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

    let mut context = Context::default();

    // Injecte `input` en tant que JSON parsé (évite l'échappement dans le source)
    let input_js = boa_engine::JsValue::from_json(&request.input, &mut context)
        .map_err(|e| format!("injection de input : {e}"))?;
    context
        .global_object()
        .set(
            boa_engine::js_string!("input"),
            input_js,
            false,
            &mut context,
        )
        .map_err(|e| format!("injection de input : {e}"))?;

    let completion = context
        .eval(Source::from_bytes(request.code.as_bytes()))
        .map_err(|e| format!("erreur JavaScript : {e}"))?;

    if completion.is_undefined() {
        return Ok("null".to_string());
    }
    let json = completion
        .to_json(&mut context)
        .map_err(|e| format!("sortie non sérialisable en JSON : {e}"))?;
    serde_json::to_string(&json).map_err(|e| format!("sérialisation : {e}"))
}
