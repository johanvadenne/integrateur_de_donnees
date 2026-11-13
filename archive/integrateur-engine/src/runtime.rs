//! Runtime Wasmtime (T-036) : configuration de l'engine, limites, fuel.

use wasmtime::{Config, Engine, Instance, Module, Store};

/// Construit l'engine Wasmtime partagé, avec le fuel activé (timeout CPU).
pub fn build_engine() -> anyhow::Result<Engine> {
    let mut config = Config::new();
    config.consume_fuel(true);
    Engine::new(&config).map_err(|e| anyhow::anyhow!("initialisation de l'engine Wasmtime : {e}"))
}

/// Compile et exécute un module trivial pour valider le runtime au démarrage.
pub fn smoke_test() -> anyhow::Result<()> {
    let engine = build_engine()?;
    let module = Module::new(
        &engine,
        r#"(module (func (export "add") (param i32 i32) (result i32)
              local.get 0 local.get 1 i32.add))"#,
    )?;
    let mut store = Store::new(&engine, ());
    store.set_fuel(10_000)?;
    let instance = Instance::new(&mut store, &module, &[])?;
    let add = instance.get_typed_func::<(i32, i32), i32>(&mut store, "add")?;
    let result = add.call(&mut store, (2, 40))?;
    anyhow::ensure!(result == 42, "résultat inattendu du module de test");
    Ok(())
}
