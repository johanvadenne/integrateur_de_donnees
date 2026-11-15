# FT-28 — Connecteurs NoSQL v0 (MongoDB, Redis, Elasticsearch)

- Statut: ready — **v0**
- Owner: Backend + Frontend
- Liens : [FT-03](03-connections-secrets.md), [FT-06](06-nodes-connectors.md),
  [FT-09](09-security-baseline.md), [FT-27](27-connector-postgresql.md),
  [catalogue](../catalogue-connecteurs-formats.md)

## Objectif

Lire et écrire des données tabulaires via **MongoDB**, **Redis** et
**Elasticsearch** depuis Source / Cible, avec secrets chiffrés et egress SSRF.

## Périmètre / Non-objectifs

**In**

| Type | Test | Lecture | Écriture |
|------|------|---------|----------|
| `mongodb` | ping | find (+ filtre JSON, limit) | insert_many |
| `redis` | PING | keys / hgetall / lrange / get | set / rpush |
| `elasticsearch` | GET / | search index (+ query JSON, limit) | bulk index ; truncate = delete_by_query |

- UI création connexion + IoPanel dédié (pas de path/format fichier)
- Cellules → strings (JSON imbriqué stringifié)

**Out**

- Upsert Mongo, Atlas URI dédiée, Redis Streams/pubsub
- OpenSearch alias séparé, agrégations ES avancées
- Cosmos, Cassandra, Neo4j, vecteurs, time-series

## Concepts & modèle de données

### Connexions

```json
{ "connector_type": "mongodb", "config": { "host", "port": 27017, "database" },
  "credentials": { "user", "password", "uri?" } }

{ "connector_type": "redis", "config": { "host", "port": 6379, "db": 0 },
  "credentials": { "user?", "password?" } }

{ "connector_type": "elasticsearch",
  "config": { "host", "port": 9200, "ssl": "prefer|require|disable" },
  "credentials": { "user", "password" } }
```

### Nœuds

```json
// mongodb
{ "connection_id", "database", "collection", "filter": "{}", "limit": 1000,
  "fields", "mappings" }

// redis (`redis_operation` pour ne pas collisionner avec mode read/write)
{ "connection_id", "redis_operation": "keys|hgetall|lrange|get|set|rpush",
  "key", "pattern", "fields", "mappings" }

// elasticsearch
{ "connection_id", "index", "query": null, "limit": 1000, "truncate": false,
  "fields", "mappings" }
```

## Contrats

- `validate_type` accepte `mongodb` | `redis` | `elasticsearch`
- `POST .../connections/{id}/test`
- `POST .../connections/{id}/read` body étendu selon type → `{ preview: { rows } }`
- Runner : branche NoSQL si type concerné (pas `parse_tabular`)

## Règles métier & sécurité

- Egress hôte avant connect
- Filtre / query JSON parsés (serde) — pas d’eval
- Redis : opérations allowlistées uniquement
- ES bodies via serde_json

## Critères d’acceptation

- [x] Créer + Tester les 3 types
- [x] Source Mongo : collection → schéma / preview
- [x] Cible Mongo : insert mappé
- [x] Redis : lecture keys/hgetall ; écriture set/rpush
- [x] ES : search ; bulk (+ truncate)
- [x] file/ftp/sftp/postgresql inchangés

## Décisions figées

- Une fiche pour le trio v0 ; autres connecteurs C = catalogue
- Flatten documents : union des clés top-level

## Références archive

- `archive/integrateur-engine/src/connectors/mongo.rs`
- `archive/integrateur-engine/src/connectors/redis.rs`
