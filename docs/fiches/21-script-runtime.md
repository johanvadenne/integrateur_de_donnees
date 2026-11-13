# FT-21 — Script : exécution réelle (langages + mode row/batch)

- Statut: ready — **v0 livré** (JS + Python + Rust via FT-05 / FT-25)
- Owner: Engine + Backend (+ Frontend polish)
- Liens : [FT-18](18-studio-module-ux-pass.md), [FT-05](05-engine-runtime.md),
  [FT-09](09-security-baseline.md), [FT-11](11-modules-edition.md),
  [FT-19](19-filtre-langages-editeur.md), [FT-25](25-rust-user-runtime.md)

## État livré (v0)

| Attendu fiche | Réalité |
|---------------|---------|
| Script JS `row` / `batch` | Runner → `script_runtime` → engine `EvalUserCode` |
| Python | Guest RustPython Wasmtime ; UI activée |
| Rust | DSL Wasmtime ([FT-25](25-rust-user-runtime.md)) ; UI activée |
| Éditeur CM6 | `CodeEditor.svelte` partagé |
| Engine gRPC Wasmtime | **Oui** ([FT-05](05-engine-runtime.md)) |

**Reste** : assets `.wasm` à builder (`guests/build.sh`) si absents
  (sinon erreur claire). Cancel mid-eval : **done** (`eval_id` +
  `CancelEval` + bouton Annuler studio live / historique / ops).
  Campagne script / `E_SCRIPT` → [FT-16](16-campagne-durcie.md) (**done**).

## Objectif

Exécuter le module **Script** selon `language` et `mode`, en sandbox.

## Périmètre / Non-objectifs

**In (v0)** : JS + Python + Rust row/batch ; CM6 ; incoming FT-20 avant script.  
**Out** : plugins WASM tiers ; FS/réseau depuis le script.

## Contrats

Façade API : `api/src/script_runtime.rs` → gRPC engine. JSON `config` inchangé.

## Critères d’acceptation

- [x] Script JS `batch` / `row` via engine
- [x] Python : run réel (guest) ou erreur claire si asset absent
- [x] Rust : exécuté via DSL Wasmtime (FT-25) ou erreur claire
- [x] Erreur syntaxe / runtime → échec
- [x] Cancel pendant script long → `cancelled` (`eval_id` + UI Annuler)
- [x] Campagne : happy script JS/Py/Rust + `E_SCRIPT` (FT-16)
- [x] Éditeur CM6 partagé avec FT-19

## Décisions figées

- JS + Python + Rust v0 via engine
- Isolation = engine Wasmtime (plus de Boa process API)
- Cancel : `POST /api/executions/:id/cancel` → `cancel_eval(eval_id)` mid-WASM

## Références

- `api/src/script_runtime.rs`, `api/src/engine_client.rs`
- `engine/guests/{js,py}`, FT-05
