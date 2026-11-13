# FT-25 — Runtime Rust utilisateur (filtre + script)

- Statut: ready — **implemented** (DSL Wasmtime)
- Owner: Engine + Backend (+ Frontend)
- Liens : [FT-05](05-engine-runtime.md), [FT-09](09-security-baseline.md),
  [FT-19](19-filtre-langages-editeur.md), [FT-21](21-script-runtime.md),
  [FT-24](24-backlog-prochaines-slices.md)

## Objectif

Exécuter `language: "rust"` pour les modules **filtre** et **script** avec le
même contrat produit que JS/Python : sandbox Wasmtime, erreurs claires,
cancel aligné FT-05 — **sans** compilation `rustc` à la volée.

## Périmètre / Non-objectifs

**In**

- Guest Wasmtime dédié : **DSL / interpréteur Rust-like limité** (pas rustc)
- Filtre : `language: "rust"` → booléen (garder / drop) sur `row`
- Script : `language: "rust"` + modes `row` / `batch` (même forme de sortie
  que JS/Python via `script_runtime`)
- Erreurs syntaxe / panic / fuel → échec run `E_EXPR` (filtre) / `E_SCRIPT`
  (script)
- UI : activer l’option Rust dans `ProcessPanel` (filtre + script)
- Cancel mid-eval aligné FT-05 (même mécanisme que JS/Python)

**Out**

- Compilation `rustc` → WASM à la volée (timeouts, cache artefacts)
- Accès FS / réseau / env process depuis le guest
- Marketplace de crates ; macros proc ; `unsafe`
- Remplacer le mini-langage `expression` existant

## Concepts & modèle de données

### Stratégie figée

**Interpréteur / DSL Rust-like** embarqué dans un guest `wasm32-wasip1`,
invoqué via `EvalUserCode` (FT-05) — même canal que JS/Python.

Pas de `rustc` host. Bornes : fuel Wasmtime + StoreLimits + WASI stdio only.

### Contrats d’entrée / sortie

| Module | Entrée guest | Sortie attendue |
|--------|--------------|-----------------|
| Filtre | `row` (map champ → valeur) | truthy → garder ; falsy → drop |
| Script `row` | `row` | map / objet ligne |
| Script `batch` | `rows` | liste de maps |

Syntaxe DSL : sous-ensemble lisible « rust-like » (idents, littéraux, `if` /
`return`, accès champs, objets `{ ...row }`) — **pas** le langage Rust
complet. Grammaire : [`engine/guests/rust/README.md`](../../engine/guests/rust/README.md).

### Config nœuds (inchangée)

Filtre / script : `language: "rust"` + `expression` / `source` existants.

## Contrats (API REST / gRPC / events UI)

- gRPC `EvalUserCode` : `language = "rust"` + source + payload row/batch
- API `script_runtime` / runner : dispatch `rust` comme JS/Python
- UI `ProcessPanel` : option Rust enabled
- Codes erreur : messages `erreur expression` / `erreur script` → `E_EXPR` /
  `E_SCRIPT`

## Règles métier & sécurité

- FT-09 : pas de FS/réseau ; fuel + mémoire ; pas de secrets dans logs d’erreur
- Panic / parse error → message métier court, pas de stack host
- Auth gRPC engine obligatoire (token / mTLS selon FT-05)
- Cancel : même sémantique que les autres guests (FT-05 CancelEval no-op v0)

## Critères d’acceptation

- [x] Filtre `language: "rust"` exécuté en sandbox ; keep/drop correct
- [x] Script Rust `row` et `batch` via engine
- [x] Syntaxe invalide → échec avec message expression/script (→ `E_EXPR` /
      `E_SCRIPT`) ; fuel via sandbox Wasmtime comme JS/Python
- [x] UI Rust activée (filtre + script) ; plus de « bientôt » disabled
- [x] Aucun appel `rustc` / écriture artefact temporaire host pour eval
- [x] Cancel mid-eval aligné FT-05 (`CancelEval` no-op v0, comme JS/Python)
- [x] Tests engine guest Rust + scénario API `script_runtime` (si engine up)
- [x] Doc guest : grammaire DSL minimale (`engine/guests/rust/README.md`)

## État livré

- Guest : `engine/guests/rust` → `engine/assets/rust_runtime.wasm`
  (`./engine/guests/build.sh rust`)
- Engine : `scripts::eval_guest("rust", …)`
- API : `normalize_lang` + runner filtre/script
- UI : `ProcessPanel` options Rust

## Décisions figées

- Piste = **DSL / interpréteur Wasmtime** (pas compile-to-WASM)
- Même façade API que JS/Python (`script_runtime` → gRPC)
- ExecutePipeline graphe engine reste **FT-24 P2** (hors cette fiche)

## Références

- Guest : `engine/guests/rust/`
- UI : `ProcessPanel.svelte`
- API : `api/src/script_runtime.rs`, `api/src/runner.rs`
- Guests JS/Python : `engine/guests/{js,py}`
