//! Guest Python (RustPython → wasm32-wasip1) — protocole FT-05 / FT-21.

use std::io::Read;

use rustpython_vm::{self as vm, builtins::PyStrRef};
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
    let mut raw = String::new();
    if let Err(e) = std::io::stdin().read_to_string(&mut raw) {
        fail(&format!("lecture stdin : {e}"));
    }
    let request: Request = match serde_json::from_str(&raw) {
        Ok(r) => r,
        Err(e) => fail(&format!("requête invalide : {e}")),
    };
    let input_json = request.input.to_string();
    let mode = request.mode.trim().to_ascii_lowercase();

    let builder = vm::Interpreter::builder(vm::Settings::default());
    let defs = rustpython_stdlib::stdlib_module_defs(&builder.ctx);
    let interpreter = builder
        .add_native_modules(&defs)
        .add_frozen_modules(rustpython_pylib::FROZEN_STDLIB)
        .init_hook(|vm| {
            use rustpython_vm::common::rc::PyRc;
            if let Some(state) = PyRc::get_mut(&mut vm.state) {
                state.config.paths.stdlib_dir = Some(rustpython_pylib::LIB_PATH.to_owned());
            }
        })
        .build();

    let result: Result<String, String> = interpreter.enter(|vm| {
        run(vm, &mode, &request.code, &input_json).map_err(|exc| {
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

fn run(
    vm: &vm::VirtualMachine,
    mode: &str,
    code: &str,
    input_json: &str,
) -> vm::PyResult<String> {
    let scope = vm.new_scope_with_builtins();
    scope
        .globals
        .set_item("INPUT_JSON", vm.ctx.new_str(input_json).into(), vm)?;
    scope
        .globals
        .set_item("MODE", vm.ctx.new_str(mode).into(), vm)?;

    let prelude = r#"
import json
_payload = json.loads(INPUT_JSON)
mode = MODE
del INPUT_JSON, MODE
if mode in ("filter", "row"):
    row = _payload
    input = _payload
else:
    rows = _payload
    input = _payload
del _payload
"#;
    vm.run_string(scope.clone(), prelude, "<prelude>")?;

    match mode {
        "filter" => {
            // Expression → assign bool to output
            let wrapped = format!("output = bool({code})\n", code = code);
            vm.run_string(scope.clone(), &wrapped, "<script>")?;
        }
        "row" | "batch" => {
            vm.run_string(scope.clone(), code, "<script>")?;
            // Prefer explicit `output`; else last convention for batch: `output` required
        }
        other => {
            return Err(vm.new_type_error(format!("mode inconnu : {other}")));
        }
    }

    let output = scope
        .globals
        .get_item("output", vm)
        .unwrap_or_else(|_| vm.ctx.none());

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
