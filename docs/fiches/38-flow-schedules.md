# FT-38 — Planification CRON

- Statut: ready — **v0**
- Owner: Backend + Frontend
- Liens : [FT-34](34-webhook-inbound.md), [FT-07](07-execution-ops.md)

## Objectif

Déclencher des runs sur flux publiés via expression cron (UTC).

## Critères

- [x] Table `flow_schedules` + tick API
- [x] `start_run(..., "schedule")`
- [x] UI studio créer / maj / révoquer
