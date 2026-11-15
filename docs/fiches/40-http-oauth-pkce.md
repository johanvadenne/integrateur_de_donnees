# FT-40 — OAuth2 authorization code + PKCE

- Statut: ready — **v0**
- Owner: Backend + Frontend
- Liens : [FT-33](33-http-oauth2-client-credentials.md), [FT-09](09-security-baseline.md)

## Objectif

`auth: oauth2_authorization_code` avec PKCE S256, start/callback, refresh chiffré.

## Critères

- [x] `/api/environments/{id}/oauth/start` + `/api/oauth/callback`
- [x] refresh avant appel métier
- [x] UI champs authorize/redirect + secret optionnel
