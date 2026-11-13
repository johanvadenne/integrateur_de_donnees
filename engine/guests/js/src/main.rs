//! Guest JS (Boa → wasm32-wasip1) — protocole FT-05 / FT-19 / FT-21.

use std::io::Read;

use boa_engine::{js_string, Context, JsString, JsValue, Source};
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

    let mut context = Context::default();
    let mode = request.mode.trim().to_ascii_lowercase();

    let global_name = match mode.as_str() {
        "filter" | "row" => "row",
        "batch" => "rows",
        other => return Err(format!("mode inconnu : {other}")),
    };

    let input_js = JsValue::from_json(&request.input, &mut context)
        .map_err(|e| format!("injection input : {e}"))?;
    context
        .register_global_property(
            JsString::from(global_name),
            input_js,
            boa_engine::property::Attribute::WRITABLE
                | boa_engine::property::Attribute::CONFIGURABLE,
        )
        .map_err(|e| format!("global : {e}"))?;

    // Alias `input` for archive-style scripts.
    let input_alias = JsValue::from_json(&request.input, &mut context)
        .map_err(|e| format!("injection input alias : {e}"))?;
    let _ = context.register_global_property(
        js_string!("input"),
        input_alias,
        boa_engine::property::Attribute::WRITABLE
            | boa_engine::property::Attribute::CONFIGURABLE,
    );

    let wrapped = match mode.as_str() {
        "filter" => format!(
            "(function(row){{ return !!({code}); }})(row)",
            code = request.code
        ),
        "row" | "batch" => format!(
            "(function({arg}){{\n{code}\n}})({arg})",
            arg = global_name,
            code = request.code
        ),
        _ => unreachable!(),
    };

    let completion = context
        .eval(Source::from_bytes(wrapped.as_bytes()))
        .map_err(|e| format!("erreur JavaScript : {e}"))?;

    if completion.is_undefined() {
        return Ok("null".into());
    }
    let json = completion
        .to_json(&mut context)
        .map_err(|e| format!("sortie non sérialisable : {e}"))?;
    serde_json::to_string(&json).map_err(|e| format!("sérialisation : {e}"))
}
