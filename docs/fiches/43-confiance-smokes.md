# FT-43 — Confiance / smokes

- Statut: ready — **v0**
- Owner: Backend + QA
- Liens : FT-37…42

## Objectif

Documenter et couvrir les smokes env des connecteurs récents + tests unitaires PKCE/cron.

## Critères

- [x] `BORDERFLOW_GCS_SMOKE`, `BORDERFLOW_SNOWFLAKE_SMOKE`, `BORDERFLOW_BIGQUERY_SMOKE`
- [x] Unit PKCE challenge + cron five-fields (`schedules::tests::cron_five_fields`)
- [x] FE ConnectionsSection champs GCS / Snowflake / BigQuery
- Note manuelle tick : démarrer l’API avec un schedule `enabled` + `SCHEDULE_TICK_SECS=5` et vérifier une exécution `trigger=schedule`
