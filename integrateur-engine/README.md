# integrateur-engine

Moteur d'exécution WASM de l'intégrateur de données — Wasmtime + gRPC (Rust).

## Rôle

- Exécution sandboxée des pipelines compilés en WebAssembly (JIT dev / AOT prod)
- Serveur gRPC (`EngineService`) consommé par `integrateur-api`
- Limites de ressources : mémoire, fuel (timeout CPU)
- Hébergera les nœuds, connecteurs et le runtime de plugins WASM

## Développement

```bash
cargo run   # smoke test Wasmtime puis serveur gRPC sur :50051
```

RPC implémentés : `HealthCheck`, `ExecutePipeline` (flux d'événements),
`CancelExecution`. `DebugPipeline` (T-095) et `CompilePipeline` (AOT scripts)
arrivent aux sprints suivants.

## Architecture d'exécution (décision v1)

L'orchestrateur exécute le DAG **nativement en Rust** ; la sandbox Wasmtime
est réservée au code non fiable (scripts utilisateur et plugins WASM, Sprint 5)
— c'est ce code qui a besoin d'isolation, pas les nœuds natifs.

- Transit de données v1 : **batch** (lignes JSON) ; streaming avec les connecteurs
- Parallélisme des branches indépendantes borné par `max_parallel_branches`
- Retry par nœud (`error_handling.retry_count` / `retry_delay_ms`)
- `on_error: stop | continue` par nœud, timeout global par exécution
- **Checkpointing (T-072)** : état de l'orchestrateur sauvegardé après chaque
  nœud dans `DATA_DIR/checkpoints/{execution_id}.json` (atomique, supprimé au
  succès) ; `ExecuteRequest.resume=true` repart du dernier checkpoint en
  sautant les nœuds terminés (T-073)
- Conditions : mini-évaluateur (`row.x == 'y' && …`, regex `~=`, coercition
  numérique des chaînes CSV) — voir `expr.rs`
- Variables `{{var.*}} {{env.*}} {{sys.*}}` résolues avant exécution

### Nœuds disponibles

| Catégorie | Types |
|-----------|-------|
| Sources | `input/inline`, `connector/file_read` (csv/json/jsonl/xlsx/xls/ods), `connector/http_request`, `connector/postgresql` (read) |
| Contrôle | `control/if_else`, `control/switch`, `control/wait`, `control/foreach` |
| Transformation | `transform/filter`, `transform/map`, `transform/join` (inner/left/outer/union), `transform/aggregate` (count/sum/avg/min/max + group by), `transform/sort`, `transform/deduplicate`, `transform/passthrough` |
| Parsers | `parser/json`, `parser/csv`, `parser/xml` (XML→JSON générique : `@attr`, `#text`, répétitions→tableaux), `parser/html` (sélecteurs CSS, `attr`, `all`), `parser/yaml`, `parser/toml` |
| Scripts | `script/javascript`, `script/python` — sandboxés WASM (voir ci-dessous) |
| Destinations | `connector/file_write` (csv/json/jsonl/xlsx), `connector/postgresql` (write insert/upsert) |

Les chemins des connecteurs fichiers sont **confinés à DATA_DIR** (pas de `..`
ni de chemins absolus). Le connecteur HTTP supporte GET/POST/PUT/PATCH/DELETE
et l'auth bearer/basic/api_key.

### Connexions du workspace et PostgreSQL (T-063)

Un nœud connecteur peut référencer une connexion déclarée (`connection_id`) :
l'API vérifie l'appartenance au workspace, **déchiffre les credentials**
(AES-256-GCM) et injecte la connexion résolue dans `ExecuteRequest.connections`.
La config du nœud surcharge la connexion (ex. `database` de test).

`connector/postgresql` délègue le mapping de types à PostgreSQL :
- lecture : `row_to_json` (requête SELECT/WITH libre, ou `table` + `limit`)
- écriture : `jsonb_populate_recordset` (`mode: insert | upsert` avec
  `conflict_key`, éventuellement composite `"a,b"`)
- identifiants validés/quotés (anti-injection), valeurs en paramètres liés

Test d'intégration gated : `TEST_PG_URL=postgresql://… cargo test` (fourni par la CI).

## Scripts sandboxés (T-056/T-057)

Les nœuds `script/javascript` et `script/python` exécutent le code utilisateur
dans des **modules WASM** chargés par Wasmtime :

| Langage | Runtime invité | Crate |
|---------|----------------|-------|
| JavaScript | [Boa](https://github.com/boa-dev/boa) (JS en Rust pur) | `guests/js/` |
| Python | [RustPython](https://github.com/RustPython/RustPython) + stdlib gelée (json, re, math, datetime, collections…) | `guests/py/` |

Isolation commune :
- aucune capability WASI hors stdio : pas de fichiers, pas de réseau
- fuel : une boucle infinie épuise son budget CPU et est tuée
- limite mémoire par script (`max_memory_mb` de la config hiérarchique)

Contrats :
- **JS** : le script voit `input` (tableau), sa dernière expression est la
  sortie — ex. `input.filter(r => r.age >= 18)`
- **Python** : le script voit `input` (liste) et affecte son résultat à
  `output` — ex. `output = [r for r in input if r['age'] >= 18]`

Build des runtimes invités (requis une fois, fait par la CI/Docker) :

```bash
rustup target add wasm32-wasip1
cargo build --release --target wasm32-wasip1 --manifest-path guests/js/Cargo.toml
cargo build --release --target wasm32-wasip1 --manifest-path guests/py/Cargo.toml
mkdir -p assets
cp guests/js/target/wasm32-wasip1/release/js-runtime.wasm assets/js_runtime.wasm
cp guests/py/target/wasm32-wasip1/release/py-runtime.wasm assets/py_runtime.wasm
```

Chemins configurables via `ENGINE_JS_RUNTIME` / `ENGINE_PY_RUNTIME`
(défaut `./assets/{js,py}_runtime.wasm`).

## Plugins WASM (T-068 → T-070)

Un nœud `plugin/<nom>` exécute un plugin **transformer** installé dans le
workspace (via l'API : `POST /api/workspaces/{id}/plugins` avec
`{ manifest, wasm_base64, icon_svg? }`). L'API valide le manifest, stocke le
module sous `DATA_DIR/plugins/{workspace}/{nom}/` (volume partagé) et injecte
`nom → chemin` dans `ExecuteRequest.plugins`.

Interface `transformer/v1` — même contrat et même sandbox que les scripts :
- stdin : `{ "config": { …config du nœud… }, "input": [ …lignes… ] }`
- stdout : JSON (tableau de lignes) ; stderr + exit(1) en cas d'erreur
- WASI stdio uniquement, fuel, limite mémoire

Le module compilé est mis en cache et invalidé si le fichier change
(réinstallation). Exemple complet de plugin : `guests/plugin-example/`
(mise en majuscules d'un champ, ~120 Ko). Les plugins **connector**
(accès réseau contrôlé) sont prévus post-v1.

## Structure

```
src/
├── main.rs          # bootstrap, serveur tonic
├── config.rs        # configuration par variables d'environnement
├── grpc.rs          # EngineService : execute (stream), cancel, health
├── template.rs      # parsing + validation du template (DAG, cycles)
├── expr.rs          # évaluateur d'expressions des conditions
├── vars.rs          # résolution {{var/env/sys}}
├── nodes.rs         # nœuds v1 (contrôle de flux)
├── orchestrator.rs  # exécution du DAG, événements, annulation
├── runtime.rs       # engine Wasmtime (scripts/plugins, Sprint 5)
├── connectors.rs    # (Sprint 5) trait Connector + connecteurs natifs
└── plugins.rs       # (Sprint 5) chargement des plugins WASM
proto/engine.proto   # SOURCE CANONIQUE du contrat gRPC
```

## gRPC

Ce repo détient la **source canonique** de `engine.proto`. Toute modification
doit être répercutée sur la copie de `integrateur-api/proto/` (vérifié en CI).
`protoc` est fourni par `protoc-bin-vendored` : rien à installer.

## Licence

AGPLv3 ou BSL — à finaliser (voir spec §1).
