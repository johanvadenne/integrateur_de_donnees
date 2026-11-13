# Guide d'installation (T-114)

Deux modes : **Docker Compose** (production auto-hébergée) ou **local sans
Docker** (développement Windows).

## 1. Docker Compose (recommandé en production)

### Prérequis
- Docker + Docker Compose v2
- 4 Go RAM, 2 CPU minimum
- Un nom de domaine si TLS (optionnel)

### Installation

```bash
# Les 4 repos au même niveau
git clone <...>/integrateur-api.git
git clone <...>/integrateur-engine.git
git clone <...>/integrateur-frontend.git
git clone <...>/integrateur-deploy.git

cd integrateur-deploy
cp .env.example .env
```

Éditer `.env` — variables **obligatoires** :

| Variable | Rôle |
|----------|------|
| `POSTGRES_PASSWORD` | Mot de passe PostgreSQL |
| `JWT_SECRET` | Signature des access tokens (longue chaîne aléatoire) |
| `ENCRYPTION_KEY` | Chiffrement AES-256 des secrets de connexions — **64 caractères hexadécimaux** (`openssl rand -hex 32`) |

Puis :

```bash
docker compose up -d --build
curl http://localhost/api/health
# → {"status":"ok","database":{"connected":true},"engine":{"healthy":true},…}
```

L'interface est sur `http://localhost/`. Le premier compte se crée via
l'écran d'inscription, puis l'onboarding crée l'organisation et le workspace.

### Notes
- Les migrations PostgreSQL sont appliquées automatiquement au démarrage de l'API.
- Le volume `app-data` est **partagé** entre l'API et le moteur (fichiers des
  pipelines, plugins, checkpoints, logs d'exécution JSONL).
- Les runtimes de scripts (JS/Python → WASM) sont compilés dans l'image du moteur.
- Notifications email : renseigner `smtp_host`, `smtp_port`, `smtp_user`,
  `smtp_password`, `smtp_from` dans les paramètres d'instance (interface admin).

### TLS
1. Obtenir des certificats (Let's Encrypt / certbot)
2. Les monter dans le container nginx (`certs/`)
3. Activer le bloc `listen 443 ssl` dans `nginx/nginx.conf` (+ HSTS/CSP)

## 2. Local sans Docker (développement Windows)

### Prérequis
- Rust stable (MSVC) + cible WASM : `rustup target add wasm32-wasip1`
- Node.js ≥ 20
- PostgreSQL en service Windows (rôle + base `integrateur`) :
  ```sql
  CREATE ROLE integrateur LOGIN PASSWORD 'integrateur';
  CREATE DATABASE integrateur OWNER integrateur;
  ```

### Compilation

```powershell
cd integrateur-api ; cargo build
cd ..\integrateur-engine ; cargo build
# Runtimes de scripts sandboxés (une fois)
cargo build --release --target wasm32-wasip1 --manifest-path guests\js\Cargo.toml
cargo build --release --target wasm32-wasip1 --manifest-path guests\py\Cargo.toml
mkdir assets -Force
copy guests\js\target\wasm32-wasip1\release\js-runtime.wasm assets\js_runtime.wasm
copy guests\py\target\wasm32-wasip1\release\py-runtime.wasm assets\py_runtime.wasm
cd ..\integrateur-frontend ; npm install
```

### Lancement

```powershell
cd integrateur-deploy
.\dev-start.cmd     # démarre tout, affiche les URLs
.\dev-logs.cmd      # logs des 3 services en direct
.\dev-stop.cmd      # arrêt
```

Application : http://localhost:5173 — API : http://localhost:8081.

## 3. Dépannage

| Symptôme | Cause probable |
|----------|----------------|
| `database.connected: false` | PostgreSQL arrêté ou `DATABASE_URL` incorrecte |
| `engine.healthy: false` | Moteur non démarré ou `ENGINE_GRPC_URL` incorrecte |
| `runtime JS introuvable` au run d'un script | Modules WASM non compilés (voir Compilation) |
| Erreur `ENCRYPTION_KEY invalide` | La clé doit faire exactement 64 caractères hex |
| Port 8080/8081 occupé | Changer `API_PORT` |
| Webhook 401 | Header `X-Webhook-Secret` absent ou incorrect (le secret n'est montré qu'à la création du trigger) |

Logs : `docker compose logs -f api` (Docker) ou `.\dev-logs.ps1 -Service api` (local).
