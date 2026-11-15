# FT-34 — Webhook inbound

- Statut: ready — **v0**
- Owner: Backend + Frontend
- Liens : [FT-07](07-execution-ops.md), [FT-09](09-security-baseline.md),
  [FT-04](04-pipelines-templates.md)

## Objectif

Déclencher un run sur un flux **publié** via `POST /api/hooks/{hook_id}`
avec secret header ; body JSON → tabulaire injecté en entrée.

## Périmètre

**In** : table `flow_webhooks` ; secret hashé (argon2) ; header
`X-BorderFlow-Secret` ; `trigger=webhook` ; rate-limit mémoire ;
UI créer / régénérer / révoquer + secret affiché une fois.

**Out** : CRON UI, HMAC multi-algo, replay store, mapping body→nœud arbitraire.

## Contrats

- `POST /api/environments/{id}/webhooks` `{ flow_id }` → `{ id, url_path, secret }`
- `GET/DELETE /api/environments/{id}/flows/{flow_id}/webhook`
- `POST /api/hooks/{id}` (public) + body JSON array|object

Injection : `_webhook_rows` sur le graphe → premier nœud source.

## Critères

- [x] Flux non publié → refus création / ingest
- [x] Secret invalide → 401 ; rate-limit → 429
- [x] Run accepté + payload tabular sur source
- [x] UI studio (boutons + bandeau URL/secret)
