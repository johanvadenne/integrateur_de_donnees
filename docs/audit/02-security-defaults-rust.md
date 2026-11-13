# Audit 02 — Insecure defaults & Rust spot-check

- **Date** : 2026-11-12
- **Périmètre** : `api/`, `engine/`, `frontend/`, `deploy/` (hors `archive/`, `node_modules`, `target`, `.cursor/skills/_vendor`)
- **Méthode** : skill `insecure-defaults` (corpus `references/*.md`) + repérage manuel type `rust-review` (panic/unwrap/unsafe sur chemins chauds)
- **Références croisées** : `docs/audit/01-ft-gap.md` (FT-03 / FT-09 / FT-10), fiche FT-09

## Synthèse

Le stack **démarre et tourne** avec des secrets et comptes **connus** si les variables d’environnement manquent — comportement voulu pour le dev local, **non fail-fast prod** (`APP_ENV=production` absent du code). Le Rust applicatif évite `unsafe` et presque tout `unwrap`/`expect` hors tests ; les mutex d’annulation gèrent le poison sans paniquer. Écart principal côté Rust « risque DoS » : pas de plafond sur la taille des JSON gRPC (`rows_json`, `graph_json`) avant `serde_json::from_str`.

## Déjà signalé (audit 01 — rappel bref)

| Élément | Où |
|--------|-----|
| `JWT_SECRET` → `dev-only-borderflow-change-me` si absent | `api/src/main.rs`, `deploy/.env.example` |
| `ENCRYPTION_KEY` → clé hex fixe `DEV_KEY` si absent | `api/src/crypto.rs`, warning stderr |

Les lignes ci-dessous restent dans la table pour exhaustivité de l’étape 2b.

## Table des constats

| Severity | Category | Location | Finding | Fix |
|----------|----------|----------|---------|-----|
| **Critical** | Fallback secrets | `api/src/main.rs` (L35–37) | `JWT_SECRET` avec fallback littéral : l’API signe les JWT avec une clé publique si la variable manque. | Refuser le boot si `JWT_SECRET` absent ou court ; exiger `openssl rand -hex 32` en prod (`APP_ENV=production`). |
| **Critical** | Fallback secrets | `api/src/crypto.rs` (L11–18) | `ENCRYPTION_KEY` absent → clé `DEV_KEY` fixe (documentée dans le fichier) ; tous les secrets de connexion chiffrés avec une clé connue. | Fail-fast sans `ENCRYPTION_KEY` valide (64 hex) en prod ; ne jamais fallback runtime. |
| **Critical** | Fallback secrets | `api/src/engine_client.rs` (L31–34), `engine/src/main.rs` (L36–39), `deploy/docker-compose.yml` (L26), `engine/Dockerfile` (L32–34), `deploy/.env.example` (L15) | `ENGINE_AUTH_TOKEN` → `dev-engine-token` (code + compose + image Docker). Quiconque connaît le défaut appelle gRPC `EvalUserCode` / pipelines si le port est joignable. | Token obligatoire au boot ; retirer la valeur par défaut du `Dockerfile` / compose ; mTLS par défaut en prod. |
| **High** | Default credentials | `api/src/main.rs` (L260–338, L341–367, L81) | Seed automatique `demo@borderflow.local` / `BorderFlow1!` (DB vide) + création idempotente `viewer@borderflow.local` / même mot de passe ; affiché sur stdout. | Désactiver seed hors dev (`APP_ENV` / flag explicite) ; mots de passe aléatoires one-shot ou comptes désactivés jusqu’à reset admin. |
| **High** | Default credentials | `deploy/docker-compose.yml` (L6–8), `deploy/.env.example`, `api/src/main.rs` (L32–33) | Postgres `borderflow:borderflow` par défaut (compose + `DATABASE_URL` fallback API). | Secrets forts obligatoires en prod ; pas de mot de passe dans le fallback `DATABASE_URL`. |
| **High** | Fail-open security | `api/src/main.rs`, `docs/fiches/10-deploy-dev.md` (critère non coché) | Aucun garde `APP_ENV=production` : secrets dev, seed démo et register ouvert peuvent coexister sur un déploiement mal configuré. | Centraliser validation au boot (secrets + désactivation seed/register). |
| **High** | Fail-open security | `api/src/main.rs` (L101–102), `api/src/auth.rs` (`register`) | Inscription publique toujours active, sans interrupteur ni rate limit. | `ALLOW_REGISTRATION=false` par défaut en prod + rate limit (FT-09). |
| **Medium** | Permissive access | `deploy/docker-compose.yml` (L25–30), `engine/Dockerfile` (L32, L36) | Engine écoute `0.0.0.0:50051` et expose le port sur l’hôte ; auth = seul token partagé, souvent le défaut dev. | Binder loopback ou réseau interne ; pas de publish host sauf dev ; mTLS + token fort. |
| **Medium** | Permissive access | `api/src/connectors/ftp.rs`, `api/src/connectors/sftp.rs` | Aucun blocage SSRF (RFC1918 / loopback / metadata) sur `host` : egress ouvert vers toute cible résolue par l’API (utilisateur authentifié). | Allowlist / denylist egress configurable (FT-09 `ALLOW_PRIVATE_EGRESS`). |
| **Medium** | Fail-open security | `api/src/main.rs` (L84–93) | CORS limité à `localhost:5173` / `127.0.0.1:5173` en dur — pas de configuration par env (FT-09 exige origines explicites hors dev). | `ALLOWED_ORIGINS` obligatoire hors dev ; refuser le boot si vide en prod. |
| **Medium** | Permissive access | `deploy/.env.example` | `ENCRYPTION_KEY` non documentée dans l’exemple deploy — risque d’oubli ops + fallback silencieux côté API. | Ajouter `ENCRYPTION_KEY` généré + note fail-fast prod. |
| **Low** | Debug / introspection | `engine/src/grpc.rs` (`health_check` L98–108) | `HealthCheck` gRPC sans `x-engine-token` : expose version engine et état runtimes WASM. | Protéger par token ou limiter au réseau de confiance / metrics internes. |
| **Low** | Debug / introspection | `api/src/connectors/ftp.rs`, `api/src/connectors/sftp.rs` | Messages `BadRequest` incluent détails d’erreur protocole (`connexion FTP : …`). | Message générique côté client ; détail en logs serveur seulement. |
| **Low** | Rust — panic DoS | `api/src/main.rs` (L273–274, L354–355) | `expect` sur `hash_password` au seed : échec Argon2 rare → panic au boot (pas requête HTTP). | Propager `Result` et `exit(1)` avec message, sans paniquer. |

## Rust spot-check (`rust-review` — périmètre léger)

| Sujet | Résultat |
|-------|----------|
| `unsafe` | **Aucune** occurrence dans `api/` et `engine/` (hors `archive/`). |
| `unwrap` / `expect` sur chemins requête | **Quasi aucun** dans le code de prod : usages concentrés dans `#[cfg(test)]` (`runner.rs`, `expr.rs`, `engine/src/pipeline.rs`, `scripts.rs`, guests). |
| Mutex | `executions.rs` / `engine/src/cancel.rs` : `lock()` via `if let Ok` — pas de panic sur mutex empoisonné. |
| Entrées non fiables | `api/src/expr.rs` : profondeur max **64** sur l’AST. Engine : `fuel=0` → `DEFAULT_FUEL` (`engine/src/scripts.rs` L17, L152). |
| gRPC / JSON | `serde_json::from_str` sur `rows_json` / `graph_json` sans limite de taille (`engine/src/grpc.rs`) → risque **épuisement mémoire** (DoS logique, pas panic Rust). |
| JWT | `Validation::default()` (`api/src/auth.rs`) — pas de constat weak-crypto sur ce point ; le risque reste le **secret par défaut** (table ci-dessus). |

## Frontend (`frontend/`)

Pas de secrets embarqués (`VITE_*` / `process.env` absents). Proxy dev Vite vers `127.0.0.1:8080` (`vite.config.ts`) — acceptable pour dev uniquement.

## Refusés / non retenus

| Candidat | Raison |
|----------|--------|
| `BIND_ADDR` défaut `127.0.0.1:8080` | Écoute loopback par défaut — restrictif, pas permissif. |
| SFTP `allow_insecure_host_key` défaut `false` | Fail-closed : connexion refusée sans empreinte (`sftp.rs` L61–64). |
| FTP plaintext | Opt-in explicite `allow_plaintext=true` (`ftp.rs` L9–19). |
| `Mutex::unwrap` dans tests engine | Hors chemin production. |
| Argon2 + AES-GCM pour mots de passe / credentials | Choix crypto conformes FT-09 (weak-crypto **non** applicable). |

## Prochaines actions suggérées (ordre)

1. Fail-fast prod (`JWT_SECRET`, `ENCRYPTION_KEY`, `ENGINE_AUTH_TOKEN`, `DATABASE_URL` sans mot de passe inline).
2. Retirer tokens/mots de passe par défaut de l’image Engine et de compose.
3. Seed démo / viewer derrière flag dev uniquement.
4. Limite taille body JSON vers engine + rate limit register/login (FT-09).
