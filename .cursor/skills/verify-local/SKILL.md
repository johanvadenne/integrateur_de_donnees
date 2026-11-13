---
name: verify-local
description: >-
  Vérifie BorderFlow en local : compose/health, cargo test, campagne
  FT-15/16 (run_ft15.sh), smoke API/UI. Use when auditing, before merge,
  after stack changes, or when the user asks verify-local / smoke / campagne.
---

# verify-local — BorderFlow

Preuves runtime locales. Complète `security-baseline` (sécu) et la campagne
documentée FT-15/16.

## Quand

- Audit v0 / non-régression
- Après changements API, engine, runner, deploy
- Avant de déclarer une FT « implemented »

## Parcours

1. **Prérequis** : Docker (ou Postgres + services), `.env` deploy sans secrets commités.
2. **Health** :
   - API health / ready (FT-10)
   - Engine gRPC ready si utilisé
3. **Tests unitaires** :
   - `cargo test` dans `api/` (et `engine/` si assets wasm présents ou tests gated)
4. **Campagne** :
   - `tests/campaign/run_ft15.sh` (FT-15 + durcie FT-16)
   - Lire `last-report.txt` ; échec = FAIL explicite
5. **Smoke API** (si stack up) :
   - login → environments → connections list → flows list
   - Sans secrets en clair dans les logs
6. **Smoke UI** (optionnel) :
   - `/login`, `/`, `/ops/executions`, `/settings`, `/flows/:id`
   - Rail FT-23 présent hors login/onboarding

## Sortie

Rapport court :

```markdown
## verify-local
- Health: OK|FAIL (…)
- cargo test api: OK|FAIL
- cargo test engine: OK|SKIP|FAIL
- Campagne: OK|FAIL (lien rapport)
- Smoke API: OK|FAIL|SKIP
- Smoke UI: OK|FAIL|SKIP
```

Ne pas inventer un vert : SKIP si prérequis absents, FAIL si assert raté.
