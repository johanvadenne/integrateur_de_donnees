# FT-46 — Ops schedules

- Statut: ready — **v0**
- Owner: Frontend + Backend
- Liens : [FT-38](38-flow-schedules.md), [FT-14](14-ops-historique-global.md), [FT-54](54-ops-schedules-calendar.md)

## Objectif

Page Ops listant les `flow_schedules` d’un environnement avec pause / reprise / suppression.

## Critères

- [x] `GET /api/environments/{id}/schedules` (+ filtres enabled/flow_id)
- [x] `PATCH` / `DELETE` `/api/environments/{id}/schedules/{schedule_id}`
- [x] Page `/ops/schedules` + lien depuis exécutions
- [x] Lien vers exécutions `trigger=schedule`

## Hors scope

Admin multi-tenant global. Calendrier mensuel → [FT-54](54-ops-schedules-calendar.md).
