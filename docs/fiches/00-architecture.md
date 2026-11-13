# FT-00 — Architecture

- Statut: ready
- Owner: Architecte
- Liens archive: `archive/spec-integrateur-v2.md` §2–3, `archive/integrateur-*`

## Objectif

Définir les frontières des services BorderFlow et leurs protocoles, pour un
rebuild web-first sans desktop.

## Périmètre / Non-objectifs

**In**

- Frontend web (SvelteKit)
- API REST (Actix / Rust)
- Moteur d’exécution (Wasmtime / gRPC)
- PostgreSQL
- Déploiement Docker Compose + reverse proxy

**Out**

- Tauri / client lourd
- Orchestration multi-région
- Remplacement immédiat du polling UI par WebSocket (évolution notée)

## Concepts & modèle de données

```
Browser → Nginx → Frontend (static/SPA)
                → API (:8080/8081)
                     → PostgreSQL
                     → Engine gRPC (:50051)
```

Responsabilités :

| Service | Fait | Ne fait pas |
|---------|------|-------------|
| Frontend | UI, brouillons locaux, appels REST | Exécuter du code métier pipeline |
| API | Auth, CRUD, RBAC, file d’exécutions, secrets chiffrés | Exécuter WASM / scripts |
| Engine | DAG natif + sandbox scripts/plugins, connecteurs | Persister le modèle métier |
| Postgres | Source de vérité applicative | Stocker gros artefacts binaires (fs/volume) |

## Contrats (API REST / gRPC / events UI)

- Frontend ↔ API : HTTP JSON REST ; auth Bearer (access JWT)
- API ↔ Engine : gRPC (protobuf partagé) — submit, stream logs/status, control
- API ↔ Postgres : sqlx, migrations versionnées
- Temps réel UI v0 : polling ; WebSocket plus tard

Versioning : semver par composant ; releases coordonnées (api + engine + front).

## Règles métier & sécurité

- Le moteur est un service isolé (réseau restreint idéalement).
- Aucun secret en clair en base (voir FT-03, FT-09).
- L’API n’exécute pas de code utilisateur.

## Critères d’acceptation

- [x] Diagramme et tableau des responsabilités à jour dans ce fichier
- [x] Ports / protocoles documentés (alignés FT-10)
- [x] Aucune dépendance Tauri dans le scaffold cible
- [x] Première slice peut démarrer API + health sans engine obligatoire (engine mockable)

## Décisions ouvertes

- Mono-repo rebuild vs multi-repo GitHub dès le jour 1 (archive était multi-dossier dans un repo)
- Nom des dossiers vivants (`api/`, `engine/`, `frontend/`, `deploy/` vs préfixe `integrateur-`)

## Références archive

- `archive/spec-integrateur-v2.md` §2, §3, §32
- `archive/integrateur-deploy/docker-compose.yml`
- `archive/integrateur-api/proto/`, `archive/integrateur-engine/proto/`
