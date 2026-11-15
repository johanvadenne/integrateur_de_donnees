# FT-45 — Webhook HMAC + replay

- Statut: ready — **v0**
- Owner: Backend + Frontend
- Liens : [FT-34](34-webhook-inbound.md)

## Objectif

Auth webhook `hmac_sha256` en plus du secret header ; anti-replay court TTL.

## Critères

- [x] `auth_mode: secret|hmac` + `signing_secret_enc` (migration)
- [x] Header `X-BorderFlow-Signature` = hex HMAC-SHA256 du body
- [x] Store replay mémoire TTL 5 min (nonce / timestamp)
- [x] FE : choix du mode à la création + affichage

## Hors scope

Multi-algo (sha1/sha512), UI Ops alertes → livré [FT-53](53-webhook-hmac-multi.md).
