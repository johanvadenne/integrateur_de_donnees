# Développer un plugin WASM (T-116)

Un plugin est un module WebAssembly (`wasm32-wasip1`) exécuté **sandboxé**
par le moteur : aucun accès fichier ni réseau, budget CPU (fuel) et limite
mémoire imposés. En v1, seuls les plugins **transformer** sont supportés
(les plugins connector viendront avec un modèle d'accès réseau contrôlé).

## Interface `transformer/v1`

Le contrat est un simple échange JSON sur stdin/stdout (modèle « commande » WASI) :

- **stdin** : `{ "config": { …config du nœud dans l'éditeur… }, "input": [ …lignes… ] }`
- **stdout** : un tableau JSON — les lignes de sortie
- **erreur** : message sur stderr + code de sortie ≠ 0

## Exemple minimal (Rust)

Le plugin d'exemple complet est dans `guests/plugin-example/` (~60 lignes) :
il met en majuscules le champ désigné par `config.field`.

```rust
use std::io::Read;
use serde_json::Value;

fn main() {
    let mut raw = String::new();
    std::io::stdin().read_to_string(&mut raw).unwrap();
    let request: Value = serde_json::from_str(&raw).expect("requête invalide");

    let field = request["config"]["field"].as_str().unwrap_or("nom");
    let output: Vec<Value> = request["input"]
        .as_array().cloned().unwrap_or_default()
        .into_iter()
        .map(|mut row| {
            if let Some(s) = row[field].as_str() {
                row[field] = Value::String(s.to_uppercase());
            }
            row
        })
        .collect();

    println!("{}", Value::Array(output));
}
```

Compilation :

```bash
rustup target add wasm32-wasip1
cargo build --release --target wasm32-wasip1
```

Tout langage compilant vers `wasm32-wasip1` convient (Rust, Go/TinyGo, C,
Zig…) tant que le module lit stdin et écrit stdout.

## Manifest

```json
{
  "name": "uppercase",
  "version": "1.0.0",
  "type": "transformer",
  "interface": "transformer/v1",
  "description": "Met un champ en majuscules",
  "author": "vous"
}
```

Contraintes : `name` en minuscules/chiffres/`-`/`_` (max 64), `type` =
`transformer`, `interface` = `transformer/v1`.

## Installation

Via l'interface (page Plugins du workspace) ou l'API (admin) :

```bash
curl -X POST $API/api/workspaces/$WS/plugins \
  -H "Authorization: Bearer $TOKEN" -H 'Content-Type: application/json' \
  -d "{
    \"manifest\": $(cat manifest.json),
    \"wasm_base64\": \"$(base64 -w0 target/wasm32-wasip1/release/mon_plugin.wasm)\"
  }"
```

Le nœud apparaît alors dans les pipelines sous le type **`plugin/<name>`**.
Réinstaller avec le même `name` met à jour le plugin (le moteur recharge le
module automatiquement — cache invalidé par date de modification).

## Limites d'exécution

| Ressource | Limite |
|-----------|--------|
| CPU | Fuel Wasmtime (boucle infinie → arrêt avec erreur claire) |
| Mémoire | `max_memory_mb` de la config hiérarchique du pipeline |
| Fichiers / réseau / horloge hôte | Aucun accès |
| Taille du module | 50 MB max à l'installation |
| Sortie | 64 MB max |
