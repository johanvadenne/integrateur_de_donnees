# FT-05 — Moteur d’exécution

- Statut: ready — **v0 + P2 partiel** (EvalUserCode, CancelEval, ExecutePipeline trivial)
- Owner: Engine
- Liens archive: spec §7–9, §18–19 ; analyse perf/sécu moteur
- Script / filtre : [FT-21](21-script-runtime.md), [FT-19](19-filtre-langages-editeur.md),
  [FT-25](25-rust-user-runtime.md)
- Backlog : [FT-24](24-backlog-prochaines-slices.md)

## État livré

| Attendu | Réalité |
|---------|---------|
| Service gRPC séparé | crate [`engine/`](../../engine/) `borderflow-engine` |
| Auth API↔engine | `x-engine-token` + **mTLS optionnel** (cert client) |
| Health | `js_ready` / `python_ready` / `rust_ready` |
| Scripts sandbox | Wasmtime fuel + StoreLimits + WASI stdio + epoch cancel |
| Guests JS / Python / Rust DSL | `engine/guests/{js,py,rust}` → `engine/assets/*_runtime.wasm` |
| EvalUserCode + CancelEval | cancel réel via epoch + `eval_id` |
| ExecutePipeline | graphe **trivial** : `inline` → `filter` / `script` / `passthrough` + stream events |
| DAG connecteurs | **toujours** dans l’API (`runner.rs`) |

**Reste** : connecteurs dans l’engine ; checkpoints / AOT.

## Objectif

Exécuter le code utilisateur non fiable de façon isolée : service gRPC +
sandbox Wasmtime (fuel, mémoire, WASI minimal) ; amorcer le graphe engine.

## Périmètre / Non-objectifs

**In**

- `HealthCheck`, `EvalUserCode`, `CancelEval`
- `ExecutePipeline` (stream `ExecutionEvent`) + `CancelExecution`
- Guests WASM JS / Python / Rust DSL
- Auth shared secret
- Smoke Wasmtime au boot

**Out (encore)**

- Orchestration connecteurs / credentials dans l’engine
- DebugPipeline ; CompilePipeline AOT

## Contrats

Proto : [`proto/borderflow/engine/v1/engine.proto`](../../proto/borderflow/engine/v1/engine.proto)

Graphe trivial `graph_json` :

```json
{
  "nodes": [
    {"id": "src", "type": "inline", "config": {"headers": ["n"], "rows": [["1"], ["2"]]}},
    {"id": "f", "type": "filter", "config": {"language": "javascript", "expression": "Number(row.n) > 1"}}
  ],
  "edges": [{"source": "src", "target": "f"}]
}
```

Types nœuds engine v0 : `inline` | `filter` | `script` | `passthrough`.

Env :

| Variable | Rôle |
|----------|------|
| `ENGINE_GRPC_ADDR` | bind engine (défaut `127.0.0.1:50051`) |
| `ENGINE_GRPC_URL` | URL client API |
| `ENGINE_AUTH_TOKEN` | secret partagé (toujours vérifié) |
| `ENGINE_ASSETS_DIR` | dossier des `.wasm` |
| `ENGINE_TLS_CERT` / `KEY` / `CA` | mTLS serveur (les 3 ou aucun) |
| `ENGINE_TLS_CLIENT_CERT` / `KEY` | mTLS client API (+ `ENGINE_TLS_CA`) |
| `ENGINE_TLS_DOMAIN` | SNI / nom attendu (défaut `localhost`) |

mTLS : `./deploy/gen_engine_mtls.sh` puis URL `https://…`.  
Build guests : `engine/guests/build.sh` (nécessite `wasm32-wasip1`).

## Critères d’acceptation

- [x] Health gRPC / ready
- [x] Auth token obligatoire sur EvalUserCode / ExecutePipeline
- [x] Eval JS/Python/Rust via Wasmtime (si assets présents)
- [x] Fuel : boucle infinie stoppée (test engine, gated wasm)
- [x] Remplacer Boa API pour filtre/script (client gRPC)
- [x] ExecutePipeline graphe trivial bout-en-bout dans l’engine (+ events stream)
- [x] Cancel mid-eval (`eval_id` + epoch Wasmtime)
- [x] Events stream logs (NodeStarted/Completed/LogEntry/Completed|Failed)
- [x] mTLS API ↔ engine (optionnel via env ; plaintext + token = défaut local)

## Décisions figées

- DAG connecteurs reste dans l’API jusqu’à slice dédiée
- Shared secret **et** mTLS optionnel (défense en profondeur)
- Guests absents → erreur explicite (pas de succès silencieux)
- Cancel epoch : une interruption peut toucher les evals concurrentes sur le
  même `Engine` (v0 single-flight recommandé)

## Références

- `engine/src/{main,grpc,scripts,pipeline,cancel,runtime,auth}.rs`
- Client : `api/src/engine_client.rs`
- Archive : fuel, WASI stdio — pas de copie monolithe ExecuteRequest archive
