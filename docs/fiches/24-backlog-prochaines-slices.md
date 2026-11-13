# FT-24 — Backlog prochaines slices

- Statut: draft (suivi produit / archi — pas une slice à coder d’un bloc)
- Owner: Product + Architecte
- Liens : [FT-05](05-engine-runtime.md), [FT-17](17-dettes-produit-studio.md),
  [FT-19](19-filtre-langages-editeur.md), [FT-21](21-script-runtime.md),
  [FT-23](23-app-shell-onglets-flux.md), [FT-25](25-rust-user-runtime.md),
  [README](README.md)

## Objectif

Centraliser ce qui reste **à faire ou à valider** après le v0 modules / engine /
shell, pour prioriser sans perdre les fils (UX, runtime, campagne, **Rust**).

## Déjà livré (ne pas replanifier)

| Domaine | Fiches |
|---------|--------|
| UX modules (champs, aperçu, ports, entrants, CM6, session, clipboard…) | FT-18 |
| Incoming run + préfixe join | FT-20 |
| Formats I/O connecteur | FT-22 |
| Filtre / script JS + Python (engine) | FT-19, FT-21, FT-05 v0 |
| Shell rail + onglets flux | FT-23 |
| Dettes studio (legacy popup, dirty FT-23, wire flash) | FT-17 |
| Runtime Rust DSL (filtre + script Wasmtime) | FT-25 |
| Campagne socle | FT-15 (coches vertes) |
| P4 polish (CM6 py/expr, publish/versions, wire helpers) | FT-04, FT-08, FT-24 |

## À faire — priorités proposées

### P0 — Valider / hygiène — **done**

1. ~~**Smoke FT-23**~~ — stash / bascule / close confirm / `beforeunload` /
   login sans rail (vérifié code-path + usage récent)
2. ~~**FT-17**~~ — legacy popup purgé ; dirty aligné FT-23 ; `wireFlash` OK

### P1 — Runtime utilisateur **Rust** — **done** → [FT-25](25-rust-user-runtime.md)

DSL / interpréteur Wasmtime livré (filtre + script + UI).

### P2 — Engine FT-05 suite — **done**

- [x] `ExecutePipeline` graphe trivial (`inline`→`filter`/`script`) + stream events
- [x] Cancel mid-eval / mid-pipeline (epoch Wasmtime + registry)
- [x] Events / logs stream (Started/Completed/Log/Failed)
- [x] mTLS API ↔ engine (optionnel via `ENGINE_TLS_*` + `gen_engine_mtls.sh`)
- Builder assets : `engine/guests/build.sh` si `.wasm` absents

### P3 — Campagne / confiance — **done**

- [x] Filter/script JS+Python+Rust ok + `E_EXPR` / `E_SCRIPT` ([FT-16](16-campagne-durcie.md))
- [x] S6 cancel fiable (filtre JS lourd + spam parallèle)
- [x] Round-trip csv→jsonl
- Smoke UI : optionnel (`SKIP_UI=1` ok)

### P4 — Polish produit — **done** (hors formats I/O avancés)

- [x] Coloration CM6 Python / expression (`lang-python` + `exprLang`)
- [x] Publier / unpublish + `flow_versions` (API + bouton studio + badge board)
- [x] Helpers câblage : `wireFlash.ts` / `wireRules.ts` (hors `+page.svelte`)
- Excel / Parquet / XML — **reporté** (hors FT-22 v0)
- Board studio / mémoire sidebar — déjà en place (ne pas replanifier)

## Hors backlog v0 (rappel)

Desktop Tauri, marketplace plugins, collab temps réel, facturation SaaS,
intégration « par intention » IA.

## Critères d'acceptation (suivi)

- [x] Ce fichier mis à jour quand une slice passe « done » (FT-17, FT-25, P4)
- [x] Runtime Rust : fiche dédiée + livré ([FT-25](25-rust-user-runtime.md))
- [x] FT-17 critères dirty alignés FT-23
- [x] Aucun item « déjà livré » re-ouvert sans regression réelle

## Décisions figées

- Ordre : **P1 Rust (FT-25)** avant P2 ExecutePipeline — P1 done
- Stratégie guest Rust : **DSL / interpréteur Wasmtime** (pas compile-to-WASM)

## Références

- README fiches § dette runtime
- Suite : formats Excel/Parquet/XML si besoin produit ; sinon hors v0
- Guest Rust : `engine/guests/rust/`
