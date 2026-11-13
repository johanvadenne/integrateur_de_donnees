//! Scripts utilisateur sandboxés (T-056) : le code JS s'exécute dans un
//! module WASM (runtime Boa compilé en wasm32-wasip1) chargé par Wasmtime.
//!
//! Isolation :
//! - aucune capability WASI hors stdio (pas de FS, pas de réseau, pas d'horloge hôte)
//! - fuel : borne le CPU (boucles infinies → trap)
//! - StoreLimits : borne la mémoire du module
//!
//! Protocole : stdin JSON `{ code, input }` → stdout JSON (valeur de complétion).

use std::collections::HashMap;
use std::sync::OnceLock;

use serde_json::{json, Value};
use wasmtime::{Engine, Linker, Module, Store, StoreLimits, StoreLimitsBuilder};
use wasmtime_wasi::p1::{self, WasiP1Ctx};
use wasmtime_wasi::p2::pipe::{MemoryInputPipe, MemoryOutputPipe};
use wasmtime_wasi::WasiCtxBuilder;

use crate::nodes::{Batch, Outputs};
use crate::runtime;

/// Budget CPU par script (instructions pondérées). Une boucle infinie
/// consomme tout le fuel puis trap — ordre de grandeur : quelques secondes.
const SCRIPT_FUEL: u64 = 2_000_000_000;
/// Taille max de la sortie du script (protège l'hôte).
const MAX_OUTPUT_BYTES: usize = 64 * 1024 * 1024;

pub(crate) struct ScriptRuntime {
    engine: Engine,
    module: Module,
}

static JS_RUNTIME: OnceLock<anyhow::Result<ScriptRuntime>> = OnceLock::new();
static PY_RUNTIME: OnceLock<anyhow::Result<ScriptRuntime>> = OnceLock::new();

/// Charge et compile un module WASM invité (scripts et plugins).
pub(crate) fn load_runtime(path: &std::path::Path) -> anyhow::Result<ScriptRuntime> {
    let engine = runtime::build_engine()?;
    let bytes = std::fs::read(path)
        .map_err(|e| anyhow::anyhow!("module WASM introuvable ({}) : {e}", path.display()))?;
    let module = Module::new(&engine, &bytes)?;
    Ok(ScriptRuntime { engine, module })
}

/// Compile le module une seule fois (le chargement Wasmtime est coûteux),
/// puis instancie à chaque exécution (isolation entre scripts).
fn script_runtime(
    cache: &'static OnceLock<anyhow::Result<ScriptRuntime>>,
    lang: &'static str,
    wasm_path: &str,
) -> anyhow::Result<&'static ScriptRuntime> {
    let path = wasm_path.to_string();
    let result = cache.get_or_init(move || {
        load_runtime(std::path::Path::new(&path)).map_err(|e| {
            anyhow::anyhow!(
                "{e} — compiler guests/ (cargo build --release --target wasm32-wasip1) \
                 puis copier dans assets/"
            )
        })
    });
    result
        .as_ref()
        .map_err(|e| anyhow::anyhow!("initialisation du runtime {lang} : {e}"))
}

struct GuestState {
    wasi: WasiP1Ctx,
    limits: StoreLimits,
}

/// `script/javascript` : exécute le code sur les lignes d'entrée.
/// Config : `{ "code": "input.filter(r => r.age >= 18)" }`
/// Le script voit `input` (tableau) ; sa dernière expression est la sortie
/// (tableau → lignes, autre valeur → une ligne, null/undefined → rien).
pub async fn javascript(
    config: &Value,
    rows: Batch,
    max_memory_mb: u64,
    wasm_path: String,
) -> anyhow::Result<Outputs> {
    execute_script(
        "script/javascript",
        &JS_RUNTIME,
        "JS",
        config,
        rows,
        max_memory_mb,
        wasm_path,
    )
    .await
}

/// `script/python` : exécute le code sur les lignes d'entrée.
/// Config : `{ "code": "output = [r for r in input if r['age'] >= 18]" }`
/// Le script voit `input` (liste) et affecte son résultat à `output`.
pub async fn python(
    config: &Value,
    rows: Batch,
    max_memory_mb: u64,
    wasm_path: String,
) -> anyhow::Result<Outputs> {
    execute_script(
        "script/python",
        &PY_RUNTIME,
        "Python",
        config,
        rows,
        max_memory_mb,
        wasm_path,
    )
    .await
}

async fn execute_script(
    node_type: &str,
    cache: &'static OnceLock<anyhow::Result<ScriptRuntime>>,
    lang: &'static str,
    config: &Value,
    rows: Batch,
    max_memory_mb: u64,
    wasm_path: String,
) -> anyhow::Result<Outputs> {
    let code = config
        .get("code")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow::anyhow!("{node_type} : config.code requis"))?
        .to_string();

    // Exécution synchrone Wasmtime → hors de l'executor tokio
    let output = tokio::task::spawn_blocking(move || {
        run_sandboxed(
            cache,
            lang,
            &wasm_path,
            &code,
            Value::Array(rows),
            max_memory_mb,
        )
    })
    .await
    .map_err(|e| anyhow::anyhow!("tâche script : {e}"))??;

    let out_rows = match output {
        Value::Array(items) => items,
        Value::Null => Vec::new(),
        other => vec![other],
    };
    Ok(HashMap::from([("output".to_string(), out_rows)]))
}

fn run_sandboxed(
    cache: &'static OnceLock<anyhow::Result<ScriptRuntime>>,
    lang: &'static str,
    wasm_path: &str,
    code: &str,
    input: Value,
    max_memory_mb: u64,
) -> anyhow::Result<Value> {
    let runtime = script_runtime(cache, lang, wasm_path)?;
    let request = json!({ "code": code, "input": input }).to_string();
    execute_wasi(runtime, request, max_memory_mb)
}

/// Exécute un module WASI invité (script ou plugin) dans la sandbox :
/// stdio mémoire uniquement, fuel, limite mémoire. `request` arrive sur
/// stdin ; la sortie stdout est parsée en JSON.
pub(crate) fn execute_wasi(
    runtime: &ScriptRuntime,
    request: String,
    max_memory_mb: u64,
) -> anyhow::Result<Value> {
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
    store.set_fuel(SCRIPT_FUEL)?;

    let mut linker: Linker<GuestState> = Linker::new(&runtime.engine);
    p1::add_to_linker_sync(&mut linker, |s: &mut GuestState| &mut s.wasi)?;

    let instance = linker.instantiate(&mut store, &runtime.module)?;
    let start = instance.get_typed_func::<(), ()>(&mut store, "_start")?;
    let run_result = start.call(&mut store, ());

    let stderr_text = String::from_utf8_lossy(&stderr.contents())
        .trim()
        .to_string();
    match run_result {
        Ok(()) => {}
        // exit(1) du guest = erreur JS propre ; autre trap = fuel/mémoire/panic
        Err(e) => {
            if let Some(exit) = e.downcast_ref::<wasmtime_wasi::I32Exit>() {
                if exit.0 != 0 {
                    anyhow::bail!(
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
                    Some(wasmtime::Trap::UnreachableCodeReached) => {
                        // OOM côté guest (StoreLimits) se manifeste en abort/unreachable
                        "mémoire du script épuisée ou abort".to_string()
                    }
                    _ => format!("{:#}", e.root_cause()),
                };
                anyhow::bail!("sandbox : {cause}");
            }
        }
    }

    let raw = stdout.contents();
    let text = String::from_utf8_lossy(&raw);
    serde_json::from_str(text.trim())
        .map_err(|e| anyhow::anyhow!("sortie du script illisible : {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chemin d'un module invité compilé (test sauté s'il n'existe pas).
    fn wasm_path() -> Option<String> {
        find_wasm(&[
            "assets/js_runtime.wasm",
            "guests/js/target/wasm32-wasip1/release/js-runtime.wasm",
        ])
    }

    fn py_wasm_path() -> Option<String> {
        find_wasm(&[
            "assets/py_runtime.wasm",
            "guests/py/target/wasm32-wasip1/release/py-runtime.wasm",
        ])
    }

    fn find_wasm(candidates: &[&str]) -> Option<String> {
        candidates
            .iter()
            .find(|p| std::path::Path::new(p).exists())
            .map(|p| p.to_string())
    }

    macro_rules! require_wasm {
        () => {
            match wasm_path() {
                Some(p) => p,
                None => {
                    eprintln!("js_runtime.wasm absent : test sauté (compiler guests/js)");
                    return;
                }
            }
        };
    }

    macro_rules! require_py_wasm {
        () => {
            match py_wasm_path() {
                Some(p) => p,
                None => {
                    eprintln!("py_runtime.wasm absent : test sauté (compiler guests/py)");
                    return;
                }
            }
        };
    }

    #[tokio::test]
    async fn script_transforms_rows() {
        let path = require_wasm!();
        let rows = vec![json!({ "age": 20 }), json!({ "age": 15 })];
        let out = javascript(
            &json!({ "code": "input.filter(r => r.age >= 18).map(r => ({ ...r, ok: true }))" }),
            rows,
            256,
            path,
        )
        .await
        .unwrap();
        assert_eq!(out["output"].len(), 1);
        assert_eq!(out["output"][0]["ok"], true);
    }

    #[tokio::test]
    async fn syntax_error_is_reported() {
        let path = require_wasm!();
        let err = javascript(
            &json!({ "code": "ceci n'est pas du JS {" }),
            vec![],
            256,
            path,
        )
        .await
        .unwrap_err();
        assert!(err.to_string().contains("JavaScript"), "{err}");
    }

    #[tokio::test]
    async fn infinite_loop_is_killed_by_fuel() {
        let path = require_wasm!();
        let err = javascript(&json!({ "code": "while (true) {}" }), vec![], 256, path)
            .await
            .unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("CPU") || msg.contains("fuel"), "{msg}");
    }

    #[tokio::test]
    async fn python_transforms_rows() {
        let path = require_py_wasm!();
        let rows = vec![json!({ "age": 20 }), json!({ "age": 15 })];
        let out = python(
            &json!({ "code":
                "output = [dict(r, ok=True) for r in input if r['age'] >= 18]" }),
            rows,
            512,
            path,
        )
        .await
        .unwrap();
        assert_eq!(out["output"].len(), 1);
        assert_eq!(out["output"][0]["ok"], true);
    }

    #[tokio::test]
    async fn python_stdlib_modules() {
        let path = require_py_wasm!();
        let out = python(
            &json!({ "code": "import re, math, datetime, collections, json\n\
                output = { 'regex': bool(re.match('^a', 'abc')), 'sqrt': math.sqrt(16) }" }),
            vec![],
            512,
            path,
        )
        .await
        .unwrap();
        assert_eq!(out["output"][0]["regex"], true);
        assert_eq!(out["output"][0]["sqrt"], 4.0);
    }

    #[tokio::test]
    async fn python_error_is_reported() {
        let path = require_py_wasm!();
        let err = python(&json!({ "code": "1/0" }), vec![], 512, path)
            .await
            .unwrap_err();
        assert!(err.to_string().contains("Python"), "{err}");
    }

    #[tokio::test]
    async fn python_infinite_loop_is_killed_by_fuel() {
        let path = require_py_wasm!();
        let err = python(&json!({ "code": "while True: pass" }), vec![], 512, path)
            .await
            .unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("CPU") || msg.contains("fuel"), "{msg}");
    }

    #[tokio::test]
    async fn no_filesystem_access() {
        let path = require_wasm!();
        // Aucune API fichier n'est exposée : l'identifiant est simplement indéfini
        let err = javascript(
            &json!({ "code": "require('fs').readFileSync('/etc/passwd')" }),
            vec![],
            256,
            path,
        )
        .await
        .unwrap_err();
        assert!(err.to_string().contains("JavaScript"), "{err}");
    }
}
