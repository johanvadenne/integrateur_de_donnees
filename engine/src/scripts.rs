//! Invités WASM (JS / Python / Rust DSL) : WASI stdio + fuel + StoreLimits (FT-05 / FT-09 / FT-25).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use anyhow::{anyhow, bail, Result};
use serde_json::Value;
use wasmtime::{Engine, Linker, Module, Store, StoreLimits, StoreLimitsBuilder};
use wasmtime_wasi::pipe::{MemoryInputPipe, MemoryOutputPipe};
use wasmtime_wasi::preview1::{self, WasiP1Ctx};
use wasmtime_wasi::{I32Exit, WasiCtxBuilder};

use crate::cancel;
use crate::runtime;

const DEFAULT_FUEL: u64 = 2_000_000_000;
const MAX_OUTPUT_BYTES: usize = 16 * 1024 * 1024;
const DEFAULT_MEMORY_MB: u64 = 256;

pub struct ScriptRuntime {
    engine: Engine,
    module: Module,
}

static JS_RUNTIME: OnceLock<Result<ScriptRuntime, String>> = OnceLock::new();
static PY_RUNTIME: OnceLock<Result<ScriptRuntime, String>> = OnceLock::new();
static RUST_RUNTIME: OnceLock<Result<ScriptRuntime, String>> = OnceLock::new();

struct GuestState {
    wasi: WasiP1Ctx,
    limits: StoreLimits,
}

fn assets_dir() -> PathBuf {
    if let Ok(p) = std::env::var("ENGINE_ASSETS_DIR") {
        return PathBuf::from(p);
    }
    let mut candidates = vec![PathBuf::from("assets"), PathBuf::from("engine/assets")];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.insert(0, dir.join("assets"));
        }
    }
    candidates
        .into_iter()
        .find(|p| p.is_dir())
        .unwrap_or_else(|| PathBuf::from("assets"))
}

fn wasm_path(name: &str) -> PathBuf {
    assets_dir().join(name)
}

pub fn js_ready() -> bool {
    wasm_path("js_runtime.wasm").is_file()
}

pub fn python_ready() -> bool {
    wasm_path("py_runtime.wasm").is_file()
}

pub fn rust_ready() -> bool {
    wasm_path("rust_runtime.wasm").is_file()
}

fn load_runtime(path: &Path) -> Result<ScriptRuntime> {
    let engine = runtime::shared_engine()?.clone();
    let bytes = std::fs::read(path)
        .map_err(|e| anyhow!("module WASM introuvable ({}) : {e}", path.display()))?;
    let module = Module::new(&engine, &bytes)?;
    Ok(ScriptRuntime { engine, module })
}

fn cached_runtime(
    cache: &'static OnceLock<Result<ScriptRuntime, String>>,
    filename: &str,
    label: &str,
) -> Result<&'static ScriptRuntime> {
    let path = wasm_path(filename);
    let result = cache.get_or_init(|| {
        load_runtime(&path).map_err(|e| {
            format!(
                "{e} — compiler guests puis placer {filename} dans {}",
                assets_dir().display()
            )
        })
    });
    match result {
        Ok(rt) => Ok(rt),
        Err(e) => bail!("runtime {label} : {e}"),
    }
}

pub fn eval_guest(
    language: &str,
    mode: &str,
    source: &str,
    rows: &[Value],
    fuel: u64,
    max_memory_mb: u64,
) -> Result<Value> {
    eval_guest_cancellable(language, mode, source, rows, fuel, max_memory_mb, None)
}

pub fn eval_guest_cancellable(
    language: &str,
    mode: &str,
    source: &str,
    rows: &[Value],
    fuel: u64,
    max_memory_mb: u64,
    cancel: Option<&AtomicBool>,
) -> Result<Value> {
    if cancel.is_some_and(|c| c.load(Ordering::SeqCst)) {
        bail!("cancelled");
    }
    let lang = language.trim().to_ascii_lowercase();
    let (cache, file, label) = match lang.as_str() {
        "javascript" | "js" => (&JS_RUNTIME, "js_runtime.wasm", "JS"),
        "python" | "py" => (&PY_RUNTIME, "py_runtime.wasm", "Python"),
        "rust" => (&RUST_RUNTIME, "rust_runtime.wasm", "Rust"),
        other => bail!("langage non supporté : {other}"),
    };
    let runtime = cached_runtime(cache, file, label)?;

    let input = match mode {
        "filter" | "row" => rows
            .first()
            .cloned()
            .unwrap_or(Value::Object(Default::default())),
        "batch" => Value::Array(rows.to_vec()),
        other => bail!("mode inconnu : {other}"),
    };
    let request = serde_json::json!({
        "code": source,
        "mode": mode,
        "input": input,
    })
    .to_string();

    execute_wasi(runtime, request, fuel, max_memory_mb, cancel)
}

fn execute_wasi(
    runtime: &ScriptRuntime,
    request: String,
    fuel: u64,
    max_memory_mb: u64,
    cancel: Option<&AtomicBool>,
) -> Result<Value> {
    let fuel = if fuel == 0 { DEFAULT_FUEL } else { fuel };
    let max_memory_mb = if max_memory_mb == 0 {
        DEFAULT_MEMORY_MB
    } else {
        max_memory_mb
    };

    let stdin = MemoryInputPipe::new(request.into_bytes());
    let stdout = MemoryOutputPipe::new(MAX_OUTPUT_BYTES);
    let stderr = MemoryOutputPipe::new(64 * 1024);

    let wasi = WasiCtxBuilder::new()
        .stdin(stdin)
        .stdout(stdout.clone())
        .stderr(stderr.clone())
        .build_p1();

    let memory_bytes = usize::try_from(max_memory_mb.clamp(16, 4096) * 1024 * 1024)?;
    let state = GuestState {
        wasi,
        limits: StoreLimitsBuilder::new()
            .memory_size(memory_bytes)
            .instances(2)
            .build(),
    };

    let mut store = Store::new(&runtime.engine, state);
    store.limiter(|s| &mut s.limits);
    store.set_fuel(fuel)?;
    // CancelEval → bump epoch ; deadline = gen+1 (voir cancel.rs).
    cancel::arm_store_deadline(&mut store);

    let mut linker: Linker<GuestState> = Linker::new(&runtime.engine);
    preview1::add_to_linker_sync(&mut linker, |s: &mut GuestState| &mut s.wasi)?;

    let instance = linker.instantiate(&mut store, &runtime.module)?;
    let start = instance.get_typed_func::<(), ()>(&mut store, "_start")?;
    let run_result = start.call(&mut store, ());

    let stderr_text = String::from_utf8_lossy(&stderr.contents())
        .trim()
        .to_string();
    match run_result {
        Ok(()) => {}
        Err(e) => {
            if cancel.is_some_and(|c| c.load(Ordering::SeqCst)) {
                bail!("cancelled");
            }
            if let Some(exit) = e.downcast_ref::<I32Exit>() {
                if exit.0 != 0 {
                    bail!(
                        "{}",
                        if stderr_text.is_empty() {
                            format!("script terminé avec le code {}", exit.0)
                        } else {
                            stderr_text
                        }
                    );
                }
            } else {
                let cause = match e.downcast_ref::<wasmtime::Trap>() {
                    Some(wasmtime::Trap::OutOfFuel) => {
                        "budget CPU épuisé (boucle infinie ?)".to_string()
                    }
                    Some(wasmtime::Trap::Interrupt) => {
                        if cancel.is_some_and(|c| c.load(Ordering::SeqCst)) {
                            bail!("cancelled");
                        }
                        "interrompu".to_string()
                    }
                    Some(wasmtime::Trap::UnreachableCodeReached) => {
                        "mémoire du script épuisée ou abort".to_string()
                    }
                    _ => format!("{:#}", e.root_cause()),
                };
                bail!("sandbox : {cause}");
            }
        }
    }

    if cancel.is_some_and(|c| c.load(Ordering::SeqCst)) {
        bail!("cancelled");
    }

    let raw = stdout.contents();
    let text = String::from_utf8_lossy(&raw);
    serde_json::from_str(text.trim()).map_err(|e| anyhow!("sortie du script illisible : {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn require_js() -> bool {
        if !js_ready() {
            eprintln!("js_runtime.wasm absent — test sauté");
            return false;
        }
        true
    }

    fn require_py() -> bool {
        if !python_ready() {
            eprintln!("py_runtime.wasm absent — test sauté");
            return false;
        }
        true
    }

    fn require_rust() -> bool {
        if !rust_ready() {
            eprintln!("rust_runtime.wasm absent — test sauté");
            return false;
        }
        true
    }

    #[test]
    fn js_filter_truthy() {
        if !require_js() {
            return;
        }
        let out = eval_guest(
            "javascript",
            "filter",
            "Number(row.n) > 1",
            &[json!({"n": "3"})],
            0,
            128,
        )
        .unwrap();
        assert_eq!(out, json!(true));
    }

    #[test]
    fn js_infinite_loop_fuel() {
        if !require_js() {
            return;
        }
        let err = eval_guest(
            "javascript",
            "batch",
            "while (true) {}",
            &[],
            5_000_000,
            128,
        )
        .unwrap_err()
        .to_string();
        assert!(
            err.contains("CPU") || err.contains("fuel") || err.contains("sandbox"),
            "{err}"
        );
    }

    #[test]
    fn py_batch_passthrough() {
        if !require_py() {
            return;
        }
        let out = eval_guest(
            "python",
            "batch",
            "output = input",
            &[json!({"a": "1"})],
            0,
            256,
        )
        .unwrap();
        assert_eq!(out, json!([{"a": "1"}]));
    }

    #[test]
    fn rust_filter_truthy() {
        if !require_rust() {
            return;
        }
        let out = eval_guest(
            "rust",
            "filter",
            "row.n > 1",
            &[json!({"n": "3"})],
            0,
            64,
        )
        .unwrap();
        assert_eq!(out, json!(true));
    }

    #[test]
    fn rust_script_row_spread() {
        if !require_rust() {
            return;
        }
        let out = eval_guest(
            "rust",
            "row",
            r#"{ ...row, "b": 2 }"#,
            &[json!({"a": "1"})],
            0,
            64,
        )
        .unwrap();
        assert_eq!(out["a"], json!("1"));
        assert_eq!(out["b"], json!(2));
    }

    #[test]
    fn rust_syntax_error() {
        if !require_rust() {
            return;
        }
        let err = eval_guest("rust", "filter", "row.n >>>", &[json!({})], 0, 64)
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("expression") || err.contains("inattendu") || err.contains(">>>"),
            "{err}"
        );
    }

    #[test]
    fn rust_filter_via_pipeline_guest() {
        if !require_js() {
            return;
        }
        let out = eval_guest(
            "javascript",
            "filter",
            "Number(row.n) >= 2",
            &[json!({"n": "2"})],
            0,
            64,
        )
        .unwrap();
        assert_eq!(out, json!(true));
    }
}
