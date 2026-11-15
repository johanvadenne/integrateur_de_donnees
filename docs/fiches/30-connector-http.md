# FT-30 — Connecteur HTTP / REST

- Statut: ready — **v0**
- Owner: Backend + Frontend
- Liens : [FT-03](03-connections-secrets.md), [FT-06](06-nodes-connectors.md),
  [FT-09](09-security-baseline.md), [FT-28](28-connectors-nosql-v0.md),
  [catalogue](../catalogue-connecteurs-formats.md)

## Objectif

Lire et écrire des données tabulaires via une API **HTTP/REST** générique
(`base_url` + path), avec auth simple et garde-fou SSRF.

## Périmètre / Non-objectifs

**In**

| Type | Test | Lecture | Écriture |
|------|------|---------|----------|
| `http` | GET `test_path` | GET `path` → JSON → tabulaire | POST/PUT/PATCH JSON **array** |

**Out**

- OAuth2 **client_credentials** → [FT-33](33-http-oauth2-client-credentials.md) ;
  webhook inbound → [FT-34](34-webhook-inbound.md) ;
  GraphQL, pagination auto, SOAP, mTLS client, NDJSON / one-row-per-request,
  query builder UI, OAuth authorization code / PKCE

## Concepts & modèle de données

### Connexions

```json
{ "connector_type": "http",
  "config": {
    "base_url": "https://api.example.com",
    "auth": "none|bearer|basic|api_key",
    "test_path": "/",
    "api_key_header": "X-Api-Key"
  },
  "credentials": {
    "token": "…",
    "user": "…", "password": "…",
    "api_key": "…"
  } }
```

### Nœud Source / Cible

```json
{ "connection_id",
  "method": "GET|POST|PUT|PATCH",
  "path": "/v1/items",
  "items_path": "data",
  "limit": 1000,
  "fields", "mappings" }
```

- Source : `method` = GET ; `items_path` optionnel (clé objet → array).
- Cible : `method` ∈ POST|PUT|PATCH ; body = array d’objets JSON.

## Contrats

- `validate_type` : `http`
- `POST .../test`, `POST .../read` (path / items_path / limit)
- Runner branche HTTP (pas `parse_tabular`)

## Règles métier & sécurité

- Schémas `http` / `https` uniquement
- `egress::validate_outbound_url` sur l’URL finale (base + path)
- `ALLOW_PRIVATE_EGRESS` pour LAN / self-host
- Pas de suivi de redirect cross-host en v0 (client reqwest défaut)

## Critères d’acceptation

- [x] Créer + Tester une connexion `http`
- [x] Source GET → schéma / preview tabulaire
- [x] Cible POST JSON array
- [x] SSRF : URL privée refusée sauf `ALLOW_PRIVATE_EGRESS`
- [x] Autres connecteurs inchangés

## Décisions figées

- Type unique `http` (pas de type `rest` séparé)
- Écriture = un seul body JSON array (pas une requête par ligne)

## Références archive

- `archive/integrateur-engine/src/connectors/rest.rs`
- `archive/integrateur-engine/src/ssrf.rs`
