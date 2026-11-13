# Audit v0 — Étape 1 : matrice FT (gap doc ↔ code)

- **Date** : 2026-11-12
- **Périmètre** : fiches `docs/fiches/FT-00` … `FT-25` (+ index README)
- **Méthode** : lecture skills `codebase-onboarding` + `fiche-technique`, exploration repo vivant (`api/`, `engine/`, `frontend/`, `deploy/`, `tests/campaign/`) — **sans** `archive/` comme source de vérité
- **Hors échec de scope** : `docs/catalogue-connecteurs-formats.md`, `docs/recherche-formats-io.md` = **wishlist** ; FT-24 = **meta backlog**

## Synthèse exécutive

Le rebuild web-first est **substantiellement livré** sur le cœur studio + exécutions + campagne (FT-07, FT-11–16, FT-19–23, FT-25). Les écarts majeurs sont :

1. **Dérive doc** : FT-01, FT-02, FT-00 et FT-09 gardent des critères `[ ]` alors que le code couvre une large part du périmètre v0.
2. **Découpage API vs Engine** : le **DAG métier complet** (connecteurs, join, control, I/O fichiers) tourne dans l’**API** (`runner.rs`) ; l’**engine** sert surtout à **EvalUserCode** / **ExecutePipeline trivial** (graphes de test, campagne P2).
3. **FT-06 / connecteurs** : modèle **source + cible** (FT-11), pas le nœud unique « Connexion » ; seulement **file | ftp | sftp** — pas SQL/HTTP v0.
4. **FT-09 sécurité** : baseline **documentée**, peu **prouvée** (pas de rate limit, secrets par défaut au boot, pas de tests SSRF/RBAC automatisés).
5. **FT-10 deploy** : compose **db + engine** ; pas de stack nginx/front/api unifiée comme dessiné FT-00 ; guests WASM absents du tree git (build Docker ou `engine/guests/build.sh` requis).

---

## Architecture — faits clés (repo vivant)

| Sujet | Réalité code |
|-------|----------------|
| **Découpage services** | Mono-repo : `api/` (Actix), `engine/` (tonic gRPC + Wasmtime), `frontend/` (SvelteKit), `proto/`, `deploy/` |
| **Exécution pipeline** | **API** : `api/src/runner.rs` — ordonnancement topologique, `source`/`target`/`filter`/`transform`/`join`/`script`/`switch`/`if_else`/… + connecteurs `api/src/connectors/*` |
| **Moteur sandbox** | **Engine** : `EvalUserCode`, `CancelEval`, `ExecutePipeline` (graphe trivial `inline\|filter\|script\|passthrough`) — proto `proto/borderflow/engine/v1/engine.proto` |
| **Pont API→engine** | Filtre/script **JS/Python/Rust** : `api/src/script_runtime.rs` → `api/src/engine_client.rs` ; filtre **expression** : `api/src/expr.rs` (**in-process API**, pas gRPC) |
| **Exécutions persistées** | `api/src/executions.rs` appelle `runner::run_graph_traced` (pas `ExecutePipeline` engine pour les flux studio) |
| **Données** | PostgreSQL, migrations `api/migrations/` (users, environments, hierarchy, ACL, connections, flows, executions, flow_versions) |
| **Connecteurs livrés** | `file`, `ftp`, `sftp` — scope **environnement** (`/api/environments/:id/connections/...`) |
| **Formats I/O fichiers** | `csv`, `json`, `jsonl`, `raw` — parsing/écriture dans API (`connectors/file.rs`, runner) |
| **Auth** | JWT access + refresh opaque hashés (`refresh_tokens`), Argon2 — routes `api/src/auth.rs`, `api/src/main.rs` |
| **Front** | Routes login/register (même page), onboarding, studio, ops, settings, profile ; shell `AppShell.svelte` + onglets flux |
| **Campagne QA** | `tests/campaign/run_ft15.sh`, scénarios durcis FT-16 |

```mermaid
flowchart LR
  Browser --> SK[SvelteKit]
  SK --> API[Actix API]
  API --> PG[(PostgreSQL)]
  API --> R[runner.rs DAG + connecteurs]
  R --> SC[script_runtime / expr]
  SC -->|JS Py Rust| ENG[Engine gRPC Wasmtime]
  ENG -.->|ExecutePipeline trivial| ENG
```

---

## Matrice complète FT

Légende **code reality** : `done` = périmètre v0 de la fiche largement en place ; `partial` = morceaux manquants ou hors critères ; `missing` = quasi rien ; `n/a` = meta / pas une feature.

| FT | Titre (court) | Claimed status (fiche / README) | Code reality | Key evidence paths | Doc drift |
|----|----------------|----------------------------------|--------------|-------------------|-----------|
| **00** | Architecture | `ready` ; critères `[ ]` | **partial** | `api/`, `engine/`, `frontend/`, `deploy/docker-compose.yml`, `docs/fiches/00-architecture.md` | Critères non cochés alors que stack `api/engine/front/db` existe ; dessin **Nginx** full stack non présent dans `deploy/` (seulement archive) ; checklist « engine mockable » non formalisée |
| **01** | Auth & RBAC | `ready` ; critères tous `[ ]` | **partial** | `api/src/auth.rs`, `api/migrations/20261110120000_init.sql`, `frontend/src/routes/login/+page.svelte`, `frontend/src/lib/stores/auth.ts` | Fiche parle **org/workspace** ; code = **environment** + `environment_members` ; pas de `GET /api/users/me/sessions` ; pas de tests auth intégrés ; RBAC 404 cross-env à valider — implémenté dans `access.rs` / handlers mais critères jamais mis à jour |
| **02** | Tenancy & hiérarchie | `ready` ; critères `[ ]` | **done** (v0) | `api/src/hierarchy.rs`, `api/src/settings.rs`, `api/src/access.rs`, `frontend/src/routes/settings/+page.svelte`, `frontend/src/routes/onboarding/+page.svelte` | Critères acceptation tous décochés alors que tree filtré par grants, membres, permissions, dernier admin protégé (`settings.rs` `count_admins`) sont en place |
| **03** | Connexions & secrets | `ready` ; 2 critères `[ ]` | **partial** | `api/src/connections.rs`, `api/src/crypto.rs`, `api/src/connectors/`, migrations connections | Doc : `workspace` + introspect ; code : **environnement**, pas d’introspect ; `ENCRYPTION_KEY` / `JWT_SECRET` par défaut (`main.rs`, `deploy/.env.example`) — critère prod fail-fast non fait |
| **04** | Pipelines / flux | `ready` | **partial** | `api/src/flows.rs`, migration `flow_versions`, `frontend/src/routes/flows/[id]/+page.svelte`, publish API routes | Import/export / hash save no-op absents (critères `[ ]` alignés) ; publish + versions **faits** |
| **05** | Engine runtime | `ready — v0 + P2 partiel` | **done** (scope fiche) | `engine/src/*`, `proto/.../engine.proto`, `api/src/engine_client.rs`, `deploy/gen_engine_mtls.sh` | Aligné sur « DAG connecteurs dans l’API » ; `engine/assets/*.wasm` **non versionnés** (`.gitkeep` seul) — build requis ; `ExecutePipeline` engine **non** utilisé pour runs studio |
| **06** | Nœuds & connecteurs | `ready` ; tous critères `[ ]` | **partial** | `frontend/src/lib/editor/catalog.ts`, `api/src/runner.rs`, FT-11 coches | Pas de nœud unique Connexion (source/cible séparés) ; pas SQL/HTTP ; contrôle flux limité au catalogue (pas retry/wait/parallel/sub-pipeline) ; garde-fous câblage partiels (`wireRules.ts`, design-issues) — **livraison réelle portée par FT-11**, pas FT-06 checklist |
| **07** | Exécutions & ops (API) | `done` | **done** | `api/src/executions.rs`, `api/src/runner.rs`, `api/migrations/20261111200000_executions.sql` | Aligné |
| **08** | Studio frontend | `ready` | **partial** | `frontend/src/routes/*`, `frontend/src/lib/editor/*`, `AppShell.svelte` | Parcours register→onboarding→studio **existe** (critère `[ ]`) ; i18n FR/EN **absent** ; panneaux redimensionnables partiels (shell FT-12 oui, pas toute la fiche) |
| **09** | Security baseline | `ready` ; tous critères `[ ]` | **partial** (surtout doc) | `docs/fiches/09-security-baseline.md`, impléments épars : Argon2, AES-GCM, mTLS engine option, CORS fixe dev | Pas rate limit ; secrets dev par défaut ; pas tests automatisés checklist ; SSRF/TLS egress non vérifiés ici |
| **10** | Deploy / dev | `ready` | **partial** | `docs/fiches/10-deploy-dev.md`, `deploy/docker-compose.yml`, `deploy/.env.example`, `engine/Dockerfile` | Doc 3 terminaux **OK** ; compose sans **front/api/nginx** ; `APP_ENV=production` fail-fast **non** |
| **11** | Modules édition | `done` | **done** | `runner.rs`, `catalog.ts`, panels `frontend/src/lib/editor/config/`, tests unitaires runner/expr | Aligné ; statut `done` cohérent |
| **12** | Module editor shell | `done` | **done** | `ModuleEditorShell.svelte`, `ModuleEditBand.svelte`, critères `[x]` | Aligné |
| **13** | Historique flux studio | `done` | **done** | Rail logs dans éditeur flux, API executions filtrée | Aligné |
| **14** | Ops historique global | `done` | **done** | `frontend/src/routes/ops/`, polling, cancel | Aligné |
| **15** | Campagne tests | `done` | **done** | `tests/campaign/run_ft15.sh`, README campagne | Aligné |
| **16** | Campagne durcie | `ready — implemented` | **done** | `tests/campaign/`, critères P3 `[x]` | Aligné (incl. csv→jsonl campagne) |
| **17** | Dettes studio | `ready` (README: **implemented**) | **done** | grep absence `node-popup`, `wireFlash.ts`, dirty FT-23 | En-tête fiche ne dit pas « implemented » vs README ; critères `[x]` dans fiche |
| **18** | UX passe modules | `implemented` | **done** (UX) ; reports runtime | `ProcessPanel`, `IoPanel`, critères UX `[x]` | Bas de fiche : 4 liens FT-19–22 encore `[ ]` alors que ces slices sont **livrées** — dette de synchronisation FT-18 |
| **19** | Filtre / langages | `ready — v0 livré` | **done** | `CodeEditor.svelte`, `exprLang.ts`, `script_runtime.rs` | Expression = API ; JS/Py/Rust = engine ; aligné |
| **20** | Incoming / join prefix | `ready — v0 livré` | **partial** | `apply_incoming`, join prefix dans `runner.rs`, tests `#[test]` | Campagne include/exclude/prefix : critère `[ ]` (FT-16 peut couvrir partiellement) |
| **21** | Script runtime | `ready — v0 livré` | **partial** | `script_runtime.rs`, engine guests | Cancel script long : critère `[ ]` ; reste OK |
| **22** | Formats I/O connecteur | `ready — v0 livré` | **partial** | `IoPanel.svelte`, `connectors/mod.rs`, tests json | Critère campagne round-trip `[ ]` **contredit** FT-16 P3 `[x] csv→jsonl` — incohérence inter-fiches |
| **23** | App shell / onglets | `ready` | **done** | `AppShell.svelte`, `OpenFlowTabs.svelte`, `openFlows.ts` | Aligné |
| **24** | Backlog slices | `draft` (meta) | **n/a** | `docs/fiches/24-backlog-prochaines-slices.md` | Suivi produit ; P2–P4 marqués done dans doc — pas une feature à implémenter |
| **25** | Runtime Rust user | `ready — implemented` | **done** | `engine/guests/rust/`, health `rust_ready`, UI langue rust | Guest Rust DSL ; wasm produit au build comme JS/Py |

---

## Détail par zone (notes d’audit)

### Fondations (FT-00 – FT-03)

- **FT-00** : Le tableau responsabilités de la fiche est **juste conceptuellement** mais les critères d’acceptation ne reflètent pas l’état du scaffold (Tauri absent du `frontend/package.json` ✓).
- **FT-01** : Flux login/register/refresh/logout **câblés** ; refresh rotation **implémentée** ; manque sessions UI/API, tests, rate limit (renvoi FT-09), terminologie org/workspace obsolète.
- **FT-02** : Hiérarchie complète + Paramètres **fonctionnels** ; seed démo au boot (`main.rs`).
- **FT-03** : Chiffrement credentials **présent** ; test + read/browse file/ftp/sftp **présents** ; chemin API = environments pas workspaces.

### Studio & modules (FT-04, FT-06, FT-08, FT-11–12, FT-17–18, FT-23)

- Éditeur Rete + catalogue **11 types** modules (`catalog.ts`) — aligné FT-11, pas la vision exhaustive FT-06 (if/else/switch oui ; for-each/retry/wait/non).
- Publication / versions : migration `20261112190000_flow_publish_versions.sql`, routes publish/unpublish.
- Shell FT-12 + dettes FT-17 + navigation FT-23 : **cohérents** avec le code.

### Runtime & engine (FT-05, FT-19–21, FT-25)

- WASM runtimes : **Dockerfile** copie `js_runtime.wasm` / `py_runtime.wasm` ; Rust guest compilé dans pipeline engine ; repo clone sec = **engine pas ready** tant que `build.sh` non exécuté.
- Tests engine **gated** sur présence wasm (`scripts.rs`, `pipeline.rs`).

### Exécutions & QA (FT-07, FT-13–16, FT-20–22)

- File d’exécutions, logs arborescents, cancel : **done**.
- Campagne socle + durcie : scripts sous `tests/campaign/` ; viewer seed `ensure_campaign_viewer` dans `main.rs`.

### Sécurité & ops (FT-09–10)

- Contrôles **partiels** par rapport à la checklist FT-09 ; mTLS engine **optionnel** réellement codé (`engine_tls.rs`, `engine/src/tls.rs`).
- Deploy : postgres + engine **dockerisés** ; API/front restent **processus host** documentés FT-10.

### Meta (FT-24)

- Backlog centralise priorités ; ne doit pas être noté « missing » en audit fonctionnel.

---

## Wishlist (non comptées comme FAIL v0)

| Document | Rôle |
|----------|------|
| `docs/catalogue-connecteurs-formats.md` | Inventaire **possible** (Airbyte, n8n, SQL, HTTP, …) — **au-delà** du livré `file\|ftp\|sftp` + 4 formats |
| `docs/recherche-formats-io.md` | Recherche formats — **pas** engagement produit |

**Livré aujourd’hui** (rappel catalogue L7–8) : connecteurs `file \| ftp \| sftp` ; formats `csv \| json \| jsonl \| raw`.

---

## Doc drift prioritaire (à corriger hors audit, si souhaité)

| Priorité | FT | Écart |
|----------|-----|--------|
| P2 | 01, 02, 00 | Mettre à jour critères / modèle (environment vs org/workspace) |
| P2 | 06 | Clarifier que FT-11 **remplace** les critères v0 FT-06 ou cocher ce qui est réellement livré |
| P2 | 18 | Cocher renvois FT-19–22 ou section « complété par » |
| P3 | 22 vs 16 | Harmoniser critère round-trip campagne |
| P3 | 17 | Aligner en-tête `Statut` avec README « implemented » |
| P3 | 09 | Lier checklist à preuves (tests) au fil des slices |

---

## Fichiers « à connaître » (onboarding condensé)

| Chemin | Pourquoi |
|--------|----------|
| `api/src/main.rs` | Carte routes REST |
| `api/src/runner.rs` | DAG métier v0 |
| `api/src/script_runtime.rs` | Filtre/script → engine |
| `api/src/executions.rs` | Modèle exécutions |
| `engine/src/grpc.rs` | Surface gRPC |
| `frontend/src/lib/editor/catalog.ts` | Catalogue modules studio |
| `frontend/src/lib/components/AppShell.svelte` | Shell FT-23 |
| `tests/campaign/run_ft15.sh` | Preuve campagne |
| `docs/fiches/README.md` | Index statuts annoncés |

---

## Prochaine étape audit-v0

Étape 2 du skill `audit-v0` : baseline sécurité (FT-09) avec preuves (`security-baseline`, `insecure-defaults`, rust-review).
