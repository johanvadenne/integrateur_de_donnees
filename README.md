# Intégrateur de données — workspace local

Espace de travail regroupant la documentation et les 4 repos du projet
(destinés à devenir des repositories GitHub indépendants — T-001).

| Dossier | Rôle |
|---------|------|
| `spec-integrateur-v2.md` | Spécifications techniques (v2.1) |
| `taches-integrateur-v2.md` | Plan de développement — 151 tâches (v2.1) |
| `integrateur-api/` | Backend API — Actix Web (Rust) |
| `integrateur-engine/` | Moteur d'exécution WASM — Wasmtime + gRPC (Rust) |
| `integrateur-frontend/` | Interface web SvelteKit + future app desktop Tauri |
| `integrateur-deploy/` | Docker Compose, Nginx, documentation d'installation |

## Démarrage rapide (dev, sans Docker)

```bash
# Terminal 1 — moteur
cd integrateur-engine && cargo run     # gRPC sur :50051

# Terminal 2 — API
cd integrateur-api && cargo run        # REST sur :8080 (BDD optionnelle en dev)

# Terminal 3 — frontend
cd integrateur-frontend && npm run dev # http://localhost:5173
```

## À faire avant le premier push

- Installer git (`winget install Git.Git`), puis `git init` dans chaque repo
- Créer les repos GitHub et configurer les protections de branches (T-001)
- Choisir la licence : AGPLv3 ou BSL (spec §1)
