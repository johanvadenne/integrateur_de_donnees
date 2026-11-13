//! Runtime Wasmtime (FT-05) : fuel + epoch interruption (cancel).

use std::sync::OnceLock;

use anyhow::{anyhow, Result};
use wasmtime::{Config, Engine, Instance, Module, Store};

static SHARED_ENGINE: OnceLock<Result<Engine, String>> = OnceLock::new();

pub fn build_engine() -> Result<Engine> {
    let mut config = Config::new();
    config.consume_fuel(true);
    config.epoch_interruption(true);
    Engine::new(&config).map_err(|e| anyhow!("Wasmtime : {e}"))
}

/// Engine partagé (epoch cancel agit sur toutes les stores actives).
pub fn shared_engine() -> Result<&'static Engine> {
    let result = SHARED_ENGINE.get_or_init(|| build_engine().map_err(|e| e.to_string()));
    match result {
        Ok(e) => Ok(e),
        Err(e) => Err(anyhow!("{e}")),
    }
}

pub fn smoke_test() -> Result<()> {
    let engine = shared_engine()?;
    let module = Module::new(
        engine,
        r#"(module (func (export "add") (param i32 i32) (result i32)
              local.get 0 local.get 1 i32.add))"#,
    )?;
    let mut store = Store::new(engine, ());
    store.set_fuel(10_000)?;
    store.set_epoch_deadline(u64::MAX);
    let instance = Instance::new(&mut store, &module, &[])?;
    let add = instance.get_typed_func::<(i32, i32), i32>(&mut store, "add")?;
    let result = add.call(&mut store, (2, 40))?;
    anyhow::ensure!(result == 42, "smoke Wasmtime inattendu");
    Ok(())
}
