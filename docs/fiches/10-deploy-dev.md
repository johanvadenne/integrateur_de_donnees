# FT-10 — Deploy & environnement de dev

- Statut: ready
- Owner: Architecte
- Liens archive: `archive/integrateur-deploy/`, analyse A1 / compose

## Objectif

Décrire comment faire tourner BorderFlow en local (Linux) et la cible Docker,
avec les variables obligatoires.

## Périmètre / Non-objectifs

**In**

- Dev local : engine gRPC, API HTTP, frontend Vite, Postgres
- Docker Compose : proxy, front, api, engine, db
- Variables d’environnement documentées
- Scripts start/stop adaptés Linux (pas seulement PowerShell Windows archive)

**Out**

- Kubernetes / Helm v0
- Desktop bundlé

## Concepts & modèle de données

Ports cibles (ajustables si collision) :

| Service | Port défaut |
|---------|-------------|
| Frontend Vite | 5173 |
| API | 8080 (alt 8081) |
| Engine gRPC | 50051 |
| Postgres | 5432 |
| Nginx (compose) | 80/443 |

## Contrats (API REST / gRPC / events UI)

- `GET /health` (API) et readiness engine
- Smoke : front charge ; API health ; (optionnel) engine health

## Règles métier & sécurité

Variables **obligatoires** hors mode dev explicite :

- `JWT_SECRET` (entropie forte)
- `ENCRYPTION_KEY` (credentials)
- `DATABASE_URL`
- `CORS_ALLOWED_ORIGIN` (prod)
- Secret/auth gRPC API↔engine

Compose : ne pas oublier `ENCRYPTION_KEY` (leçon archive A1).
Conteneurs non-root ; pas de secrets dans l’image.

## Démarrage local (Linux)

```bash
# 1) Postgres (Docker — recommandé)
cp deploy/.env.example deploy/.env   # optionnel
docker compose -f deploy/docker-compose.yml up -d db

# 2) Guests WASM (une fois) + engine gRPC (FT-05)
./engine/guests/build.sh
export ALLOW_INSECURE_DEFAULTS=true ENGINE_AUTH_TOKEN=dev-engine-token ENGINE_ASSETS_DIR=engine/assets
cargo run -p borderflow-engine
# mTLS optionnel : ./deploy/gen_engine_mtls.sh puis ENGINE_TLS_* +
# ENGINE_GRPC_URL=https://127.0.0.1:50051 (voir deploy/.env.example)

# 3) API (migrations + seed démo au boot)
# FT-09 : hors prod, ALLOW_INSECURE_DEFAULTS=true autorise les secrets dév.
export ALLOW_INSECURE_DEFAULTS=true
export DATABASE_URL=postgres://borderflow:borderflow@127.0.0.1:5432/borderflow
export ENGINE_GRPC_URL=http://127.0.0.1:50051 ENGINE_AUTH_TOKEN=dev-engine-token
export JWT_SECRET=dev-only-borderflow-change-me
export ENCRYPTION_KEY=000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f
cd api && cargo run

# 4) Frontend
cd frontend && npm run dev -- --host 127.0.0.1
```

Compose : `docker compose -f deploy/docker-compose.yml up -d db engine` (engine
build Docker compile aussi les guests).

Compte seed (si base vide) : `demo@borderflow.local` / `BorderFlow1!`.

Health : `GET http://127.0.0.1:8080/health`

Sans Docker : n’importe quel Postgres 17 joignable via `DATABASE_URL` convient (même user/db/mdp que `.env.example`).

## Critères d’acceptation

- [x] Doc « 3 terminaux » ou compose up reproductible sur Linux
- [x] `.env.example` à la racine deploy sans secrets réels
- [x] Healthchecks documentés
- [ ] Refus de boot si secrets manquants en `APP_ENV=production`

## Décisions ouvertes

- Noms des dossiers vivants au scaffold
- Image unique vs multi-images

## Références archive

- `archive/integrateur-deploy/`
- `archive/README.md`
- `archive/analyse/04-autres.md` A1
- `archive/.claude/skills/verify/SKILL.md` (à réécrire Linux → skill `verify-local`)
