# FT-33 — HTTP OAuth2 client_credentials

- Statut: ready — **v0**
- Owner: Backend + Frontend
- Liens : [FT-30](30-connector-http.md), [FT-09](09-security-baseline.md),
  [catalogue](../catalogue-connecteurs-formats.md)

## Objectif

Étendre le connecteur `http` avec `auth: oauth2_client_credentials` :
échange token avant chaque requête métier, cache mémoire court.

## Périmètre

**In** : `token_url`, `client_id`, secret `client_secret`, `scope?` ;
SSRF sur `token_url` ; Bearer sur l’appel ; cache `expires_in − 30s`.

**Out** : authorization code / PKCE, refresh persisté, providers dédiés.

## Connexion

```json
{ "connector_type": "http",
  "config": {
    "base_url": "https://api.example.com",
    "auth": "oauth2_client_credentials",
    "token_url": "https://idp.example.com/oauth/token",
    "client_id": "…",
    "scope": "read"
  },
  "credentials": { "client_secret": "…" } }
```

## Critères

- [x] Sanitize config/credentials + SSRF token_url
- [x] `ensure_oauth_token` + Bearer
- [x] UI auth select + champs token
- [x] Tests unitaires apply_auth oauth
