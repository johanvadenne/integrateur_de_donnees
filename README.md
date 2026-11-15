# BorderFlow

Plateforme web d’intégration de données : composer des pipelines en nœuds,
les exécuter dans un moteur isolé (WASM), et les opérer (exécutions, logs,
planifications) depuis la même interface.

> *Composer un flux, le lancer en confiance, comprendre ce qui s’est passé.*

## État du dépôt

Branche active de reconstruction : **`rebuild/from-scratch`**.

Le code applicatif est **reconstruit depuis zéro**. L’ancien monorepo v2 est
conservé en lecture seule sous [`archive/`](archive/) (spec, analyses, retours,
implémentation de référence).

- Vision produit : [`docs/vision.md`](docs/vision.md)
- Fiches techniques : [`docs/fiches/`](docs/fiches/) — messaging durci : [FT-56](docs/fiches/56-messaging-advanced.md) (Kafka at-least-once, Rabbit confirms ; Avro wire [FT-52](docs/fiches/52-schema-registry-avro.md))
- Agents / skills Cursor : [`AGENTS.md`](AGENTS.md), [`.cursor/`](.cursor/)

## Architecture cible

| Composant | Stack | Rôle |
|-----------|-------|------|
| Frontend | SvelteKit | Studio, ops, admin (web uniquement) |
| API | Rust / Actix | Auth, CRUD, orchestration |
| Moteur | Rust / Wasmtime + gRPC | Exécution sandboxée |
| Données / deploy | PostgreSQL + Docker | Persistance et installation |

**Hors scope immédiat :** application desktop Tauri.

## Démarrer (slice auth)

```bash
# Terminal 1 — API
cd api && cargo run          # http://127.0.0.1:8080

# Terminal 2 — frontend
cd frontend && npm install && npm run dev   # http://localhost:5173
```

Page de connexion : `/login`  
Compte démo : `demo@borderflow.local` / `BorderFlow1!`

## Licence

À finaliser (AGPLv3 ou BSL — voir archive / décisions produit).
