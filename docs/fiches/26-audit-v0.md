# FT-26 — Audit v0 BorderFlow (rapport)

- Statut: ready
- Owner: QA + Architecte + Security
- Date: 2026-11-12
- Skills : `audit-v0` + stack A/B/C/D (E wishlist exclu)
- Détails : [`docs/audit/`](../audit/)

## Objectif

Photographier l’état réel du rebuild v0 : livré vs doc, sécu FT-09, preuves
runtime, bugs, UX, supply-chain — et une worklist priorisée.

## Executive summary

**Le cœur produit studio / exécutions / campagne / shell est largement livré.**
**La posture prod FT-09 est nettement renforcée** (fail-fast secrets, egress,
engine gRPC, RBAC connexions, auth surface) — il reste surtout **tests
d’intégration auth/RBAC** et **verify-local stack up**. Bugs runtime P0
(cancel WASM, polling onglets) **fixés** (2026-11-12).

Catalogues connecteurs/formats = wishlist, pas des FAIL de scope.

## Matrice FT (synthèse)

| Zone | Verdict |
|------|---------|
| FT-07, 11–17, 19–23, 25 | Alignés code (détail → `01-ft-gap.md`) |
| FT-03 / 22 | Connecteurs `file|ftp|sftp` + 4 formats — OK v0 |
| FT-05 | EvalUserCode OK ; ExecutePipeline pas sur path prod runs |
| FT-06 | Vision « nœud Connexion » + SQL/HTTP **non** livrée |
| FT-09 | **Partiel** — contrôles prod livrés ; tests auto incomplets |
| FT-01/02/00/08 | Alignés code ; coches MAJ 2026-11-13 |
| FT-04 | Export/import/hash no-op ouverts |
| FT-24 | Backlog meta — n/a |

## Sécu (C + insecure-defaults + rust)

Sources : `02-security-review-cursor.md`, `02-security-defaults-rust.md`

| P | Finding |
|---|---------|
| P0 | ~~JWT / ENCRYPTION_KEY / ENGINE_AUTH_TOKEN defaults sans fail-fast~~ **fixé** (`boot_secrets`, `ALLOW_INSECURE_DEFAULTS`) |
| P0 | ~~Engine gRPC : token dév, health ouvert, bind large Docker~~ **fixé** (health auth, compose sans publish, Dockerfile sans défaut) |
| P0 | ~~Pas de filtre egress SSRF FTP/SFTP~~ **fixé** (`egress.rs`, `ALLOW_PRIVATE_EGRESS`) |
| P1 | ~~Connections sans resource_grants ; browse_host large~~ **fixé** (grants `connection`, filtres, `ALLOW_HOST_BROWSE`) |
| P1 | ~~Pas de rate limit auth ; register ouvert~~ **fixé** (`AuthRateLimit`, `ALLOW_PUBLIC_REGISTER`) |
| P1 | ~~Cross-tenant 401 vs 404~~ **fixé** (`AppError::NotFound` + `require_member`) |
| P2 | ~~CORS/headers prod ; refresh reuse~~ **fixé** (`CORS_ALLOWED_ORIGIN`, headers, HSTS opt., family revoke) ; tests auto FT-09 **partiel** (unit : egress, 404) |

Points positifs : Argon2, AES-GCM credentials, WASM fuel/memory, SFTP host-key.

## Runtime / verify-local

Voir `03-verify-local.md` (2026-11-13) :

- API / engine / db : **OK**
- `cargo test -p borderflow-api` : **OK** (21)
- `tests/ft09_smoke.sh` : **OK**
- Campagne FT-15 : **OK** (`CAMPAGNE OK`, csv→jsonl inclus)

## Bugs (Bugbot)

Voir `04-bugbot.md` — P0 cancel mid-WASM / poll onglets / ops `[id]` / dirty F5 meta
**fixés** (2026-11-12) ; drafts graphe F5 restent mémoire-seule (bannière session).

## UX / a11y

Voir `05-ux-a11y.md` — P0 draft F5 **documenté** ; P1 focus-visible, Escape
`ConfirmDialog`, dirty `aria-label`, canvas flèches/nudge, labels settings /
CodeMirror `:focus-within` **fixés**.

## Supply-chain

Voir `06-supply-chain.md` — ~~P0 double `Cargo.lock`~~ **fixé** (lock racine ;
CI `cargo audit` avec continue-on-error) ; npm 6 low encore ouvert.

## ADR courts (écarts)

1. **DAG prod = API runner** ; engine = sandbox Eval (+ pipeline trivial tests).
2. **FT-06 reporté** : source/cible séparés acceptés pour v0 ; nœud Connexion = slice future.
3. **Drafts onglets** : `sessionStorage` (FT-23 maj 2026-11-13) — F5 restaure le brouillon.

## Worklist priorisée

| Ordre | Item | Owner |
|-------|------|-------|
| 1 | ~~Fail-fast secrets + purge defaults compose/Dockerfile~~ **done** | Backend / Deploy |
| 2 | ~~Egress deny + engine bind/token/health~~ **done** | Backend / Engine |
| 3 | ~~Cancel runner + eval_id + poll onglets~~ **done** (+ ops id, dirty meta) | Backend / Frontend |
| 4 | ~~RBAC connexions + 404 + rate limit~~ **done** | Backend |
| 5 | ~~Unifier Cargo.lock ; cargo audit CI~~ **done** | Archi |
| 6 | ~~Focus-visible + modales + canvas clavier + labels settings~~ **done** | Frontend |
| 7 | ~~Tests auto FT-09~~ **done** (`ft09_checks` + `ft09_smoke.sh` + Viewer RBAC campagne) | QA |
| 8 | ~~Aligner coches FT-00/01/02/08/18/22~~ **done** (2026-11-13) | Archi |
| 9 | ~~Relancer verify-local stack up + campagne~~ **done** (2026-11-13) | QA |

## Critères d’acceptation (cette fiche)

- [x] Stack skills A+B+C+D installée / créée
- [x] Rapports sous `docs/audit/`
- [x] Worklist P0–P2 explicite
- [x] Fixes P0 sécu/cancel/onglets (2026-11-12)

## Références

- Skills : `.cursor/skills/{audit-v0,verify-local,security-baseline,…}`
- Subagents : security-review, bugbot
