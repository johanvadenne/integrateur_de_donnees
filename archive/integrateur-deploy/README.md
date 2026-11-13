# integrateur-deploy

Déploiement de l'intégrateur de données : Docker Compose, configuration Nginx,
documentation d'installation.

## Développement local sans Docker (Windows)

Prérequis : PostgreSQL installé en service Windows (rôle/base `integrateur`),
binaires compilés (`cargo build` dans integrateur-api et integrateur-engine),
`npm install` fait dans integrateur-frontend.

| Script | Rôle |
|--------|------|
| `dev-start.cmd` (ou `.\dev-start.ps1`) | Démarre PostgreSQL + moteur + API (:8081) + frontend (:5173), affiche les URLs — idempotent |
| `dev-logs.cmd` (ou `.\dev-logs.ps1`) | Suit les logs des 3 services en direct, fusionnés et préfixés — options `-Service api\|engine\|front`, `-Tail N` |
| `dev-stop.cmd` (ou `.\dev-start.ps1 -Stop`) | Arrête moteur + API + frontend (PostgreSQL reste actif) |

Les `.cmd` se lancent par double-clic (ils contournent l'ExecutionPolicy).
Application : http://localhost:5173 — logs bruts dans `..\.local-logs\`,
données des pipelines dans `..\.local-data\`.

## Installation rapide

```bash
# Cloner les 4 repos au même niveau
git clone <...>/integrateur-api.git
git clone <...>/integrateur-engine.git
git clone <...>/integrateur-frontend.git
git clone <...>/integrateur-deploy.git

cd integrateur-deploy
cp .env.example .env    # définir POSTGRES_PASSWORD et JWT_SECRET
docker compose up -d --build

curl http://localhost/api/health
```

## Services

| Service  | Image / Build           | Port interne |
|----------|-------------------------|--------------|
| nginx    | nginx:alpine            | 80 (exposé)  |
| frontend | ../integrateur-frontend | 80           |
| api      | ../integrateur-api      | 8080         |
| engine   | ../integrateur-engine   | 50051 (gRPC) |
| db       | postgres:17-alpine      | 5432         |

Les migrations sont appliquées automatiquement au démarrage de l'API.

## TLS

Voir `docs/installation.md` (à compléter — T-114) : certificats Let's Encrypt
montés en volume + activation du bloc 443 dans `nginx/nginx.conf`.

## Licence

AGPLv3 ou BSL — à finaliser (voir spec §1).
