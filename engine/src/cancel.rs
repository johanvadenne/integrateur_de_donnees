//! Annulation mid-eval / mid-pipeline (FT-05 P2) via epoch Wasmtime.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use wasmtime::Engine;

/// Génération d’epoch : chaque cancel incrémente ; les stores utilisent `gen+1`
/// comme deadline pour ne pas retrapper immédiatement après un cancel précédent.
static EPOCH_GEN: AtomicU64 = AtomicU64::new(0);

pub fn arm_store_deadline<T>(store: &mut wasmtime::Store<T>) {
    let gen = EPOCH_GEN.load(Ordering::SeqCst);
    store.set_epoch_deadline(gen + 1);
}

fn bump_epoch(engine: &Engine) {
    EPOCH_GEN.fetch_add(1, Ordering::SeqCst);
    engine.increment_epoch();
}

#[derive(Default)]
pub struct CancelRegistry {
    evals: Mutex<HashMap<String, Arc<AtomicBool>>>,
    executions: Mutex<HashMap<String, Arc<AtomicBool>>>,
}

impl CancelRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn begin_eval(&self, eval_id: &str) -> Option<Arc<AtomicBool>> {
        let id = eval_id.trim();
        if id.is_empty() {
            return None;
        }
        let flag = Arc::new(AtomicBool::new(false));
        if let Ok(mut map) = self.evals.lock() {
            map.insert(id.to_string(), flag.clone());
        }
        Some(flag)
    }

    pub fn end_eval(&self, eval_id: &str) {
        let id = eval_id.trim();
        if id.is_empty() {
            return;
        }
        if let Ok(mut map) = self.evals.lock() {
            map.remove(id);
        }
    }

    pub fn cancel_eval(&self, eval_id: &str, engine: &Engine) -> bool {
        let id = eval_id.trim();
        if id.is_empty() {
            return false;
        }
        let found = self
            .evals
            .lock()
            .ok()
            .and_then(|map| map.get(id).cloned())
            .map(|f| {
                f.store(true, Ordering::SeqCst);
                true
            })
            .unwrap_or(false);
        if found {
            bump_epoch(engine);
        }
        found
    }

    pub fn begin_execution(&self, execution_id: &str) -> Arc<AtomicBool> {
        let flag = Arc::new(AtomicBool::new(false));
        if let Ok(mut map) = self.executions.lock() {
            map.insert(execution_id.to_string(), flag.clone());
        }
        flag
    }

    pub fn end_execution(&self, execution_id: &str) {
        if let Ok(mut map) = self.executions.lock() {
            map.remove(execution_id);
        }
    }

    pub fn cancel_execution(&self, execution_id: &str, engine: &Engine) -> bool {
        let id = execution_id.trim();
        if id.is_empty() {
            return false;
        }
        let found = self
            .executions
            .lock()
            .ok()
            .and_then(|map| map.get(id).cloned())
            .map(|f| {
                f.store(true, Ordering::SeqCst);
                true
            })
            .unwrap_or(false);
        if found {
            bump_epoch(engine);
        }
        found
    }
}
