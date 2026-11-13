//! Runtime Python sandboxé (T-057).
//!
//! Protocole WASI (identique au runtime JS) :
//! - stdin  : JSON `{ "code": "…", "input": [ …lignes… ] }`
//! - stdout : JSON — valeur de la variable `output` du script (absente → null)
//! - stderr + exit(1) : message d'erreur (syntaxe ou runtime)
//!
//! Le script voit la variable globale `input` (liste des lignes) et affecte
//! son résultat à `output`. Modules disponibles : stdlib RustPython gelée
//! (json, re, math, datetime, collections, …). Aucun accès système : le
//! module tourne dans Wasmtime sans capability WASI autre que stdio.

use std::io::Read;

use rustpython_vm::{self as vm, builtins::PyStrRef};
use serde::Deserialize;

#[derive(Deserialize)]
struct Request {
    code: String,
    #[serde(default)]
    input: serde_json::Value,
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
    let input_json = request.input.to_string();

    let builder = vm::Interpreter::builder(vm::Settings::default());
    let defs = rustpython_stdlib::stdlib_module_defs(&builder.ctx);
    let interpreter = builder
        .add_native_modules(&defs)
        .add_frozen_modules(rustpython_pylib::FROZEN_STDLIB)
        // Indique le chemin de la stdlib gelée (requis pour les codecs/encodings)
        .init_hook(|vm| {
            use rustpython_vm::common::rc::PyRc;
            if let Some(state) = PyRc::get_mut(&mut vm.state) {
                state.config.paths.stdlib_dir = Some(rustpython_pylib::LIB_PATH.to_owned());
            }
        })
        .build();

    let result: Result<String, String> = interpreter.enter(|vm| {
        run(vm, &request.code, &input_json).map_err(|exc| {
            let mut message = String::new();
            vm.write_exception(&mut message, &exc).ok();
            let message = message.trim();
            if message.is_empty() {
                "erreur Python inconnue".to_string()
            } else {
                format!("erreur Python : {message}")
            }
        })
    });

    match result {
        Ok(json) => println!("{json}"),
        Err(message) => fail(&message),
    }
}

fn run(vm: &vm::VirtualMachine, code: &str, input_json: &str) -> vm::PyResult<String> {
    let scope = vm.new_scope_with_builtins();

    // Injecte `input` : json.loads évite tout échappement dans le source
    scope
        .globals
        .set_item("INPUT_JSON", vm.ctx.new_str(input_json).into(), vm)?;
    vm.run_string(
        scope.clone(),
        "import json\ninput = json.loads(INPUT_JSON)\ndel INPUT_JSON\n",
        "<prelude>",
    )?;

    vm.run_string(scope.clone(), code, "<script>")?;

    let output = scope
        .globals
        .get_item("output", vm)
        .unwrap_or_else(|_| vm.ctx.none());

    // Sérialisation via le module json du VM (gère dict/list/str/num/bool/None)
    let json_mod = vm.import("json", 0)?;
    let dumps = json_mod.get_attr("dumps", vm)?;
    let serialized = dumps.call((output,), vm)?;
    let text: PyStrRef = serialized.try_into_value(vm)?;
    Ok(text.to_string())
}

fn fail(message: &str) -> ! {
    eprintln!("{message}");
    std::process::exit(1);
}
