use anyhow::Context;

#[derive(Clone, Debug)]
pub struct EngineConfig {
    pub host: String,
    pub port: u16,
    /// Défauts de l'instance — surchargés par ExecuteRequest.limits (config hiérarchique)
    pub default_max_memory_mb: u64,
    pub default_max_execution_time_s: u64,
    pub data_dir: String,
    /// Module WASM du runtime JavaScript (Boa compilé en wasm32-wasip1)
    pub js_runtime_wasm: String,
    /// Module WASM du runtime Python (RustPython compilé en wasm32-wasip1)
    pub py_runtime_wasm: String,
    /// Jeton partagé API↔moteur (SC1). Absent = auth désactivée (dev local).
    /// Callers: main, grpc interceptor. Instruction: « ok tu peux maintenant continuer ».
    pub grpc_token: Option<String>,
}

impl EngineConfig {
    pub fn from_env() -> anyhow::Result<Self> {
        Ok(Self {
            host: env_or("ENGINE_HOST", "0.0.0.0"),
            port: env_or("ENGINE_PORT", "50051")
                .parse()
                .context("ENGINE_PORT invalide")?,
            default_max_memory_mb: env_or("ENGINE_MAX_MEMORY_MB", "512")
                .parse()
                .context("ENGINE_MAX_MEMORY_MB invalide")?,
            default_max_execution_time_s: env_or("ENGINE_MAX_EXECUTION_TIME_S", "3600")
                .parse()
                .context("ENGINE_MAX_EXECUTION_TIME_S invalide")?,
            data_dir: env_or("DATA_DIR", "./data"),
            js_runtime_wasm: env_or("ENGINE_JS_RUNTIME", "./assets/js_runtime.wasm"),
            py_runtime_wasm: env_or("ENGINE_PY_RUNTIME", "./assets/py_runtime.wasm"),
            grpc_token: std::env::var("ENGINE_GRPC_TOKEN")
                .ok()
                .filter(|s| !s.is_empty()),
        })
    }
}

fn env_or(key: &str, default: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| default.to_string())
}
