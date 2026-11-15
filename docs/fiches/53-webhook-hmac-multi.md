# FT-53 — Webhook HMAC multi-algo + journal ingest Ops

- Statut: ready — **v0**
- Owner: Backend + Frontend
- Liens : [FT-34](34-webhook-inbound.md), [FT-45](45-webhook-hmac.md), [FT-14](14-ops-historique-global.md)

## Objectif

Étendre l’auth HMAC des webhooks (algo + header signature configurables) et exposer
un journal des tentatives d’ingest (succès / échecs) côté Ops.

## Contrat données

Table `flow_webhooks` :

- `hmac_algo` : `sha256` | `sha1` | `sha512` (défaut `sha256`)
- `signature_header` : nom du header HTTP (défaut `X-BorderFlow-Signature`)

Table `webhook_ingest_events` :

- `id`, `hook_id`, `environment_id`, `ok`, `reason`, `created_at`

## API

- `POST /api/environments/{id}/webhooks` — corps optionnel :
  `auth_mode`, `hmac_algo`, `signature_header`
- `GET …/flows/{flow_id}/webhook` — retourne aussi `hmac_algo`, `signature_header`
- `POST /api/hooks/{id}` (public) — vérifie HMAC selon algo / header enregistrés ;
  préfixe optionnel `{algo}=` sur la signature hex
- `GET /api/environments/{id}/webhook-events` — query `ok`, `hook_id`, `limit`

## UI

- `/ops/webhook-events` — liste avec filtre échecs / OK / tous
- Lien depuis `/ops/executions` et `/ops/schedules`

## Critères

- [x] Migration colonnes + table événements
- [x] Ingest multi-algo + header configurable
- [x] Persistance échecs (et succès) ingest
- [x] API liste + page Ops

## Hors scope

Rétention / purge automatique des événements, alertes temps réel.