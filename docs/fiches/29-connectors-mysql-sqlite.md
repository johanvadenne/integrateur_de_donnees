# FT-29 — Connecteurs MySQL + SQLite

- Statut: ready — **v0**
- Owner: Backend + Frontend
- Liens : [FT-03](03-connections-secrets.md), [FT-06](06-nodes-connectors.md),
  [FT-09](09-security-baseline.md), [FT-27](27-connector-postgresql.md),
  [catalogue](../catalogue-connecteurs-formats.md)

## Objectif

Lire et écrire des données tabulaires via **MySQL** (MariaDB compatible) et
**SQLite**, même contrat nœud que PostgreSQL.

## Périmètre / Non-objectifs

**In**

| Type | Test | Lecture | Écriture |
|------|------|---------|----------|
| `mysql` | `SELECT 1` | table / SELECT·WITH + limit | INSERT `?` ; TRUNCATE |
| `sqlite` | `SELECT 1` | table / SELECT·WITH + limit | INSERT `?` ; DELETE FROM (truncate) |

**Out**

- Upsert, type `mariadb` séparé, CDC, pool long-lived, introspect avancé

## Concepts & modèle de données

### Connexions

```json
{ "connector_type": "mysql",
  "config": { "host", "port": 3306, "database", "ssl": "prefer|require|disable" },
  "credentials": { "user", "password" } }

{ "connector_type": "sqlite",
  "config": { "path": "/abs/path/to.db" } }
```

### Nœud Source / Cible

```json
{ "connection_id", "table", "query", "limit", "truncate", "fields", "mappings" }
```

## Contrats

- `validate_type` : `mysql` | `sqlite`
- `POST .../test`, `POST .../read` (table/query/limit)
- Runner branche SQL (pas `parse_tabular`)

## Règles métier & sécurité

- MySQL : egress hôte ; identifiants quotés `` ` `` ; binds `?`
- SQLite : chemin fichier non vide ; pas de secrets ; binds `?`
- Query : SELECT/WITH uniquement

## Critères d’acceptation

- [x] Créer + Tester MySQL et SQLite
- [x] Source : table → schéma / preview
- [x] Cible : INSERT (+ truncate)
- [x] Query non-SELECT → erreur
- [x] Autres connecteurs inchangés

## Décisions figées

- `mysql` couvre MariaDB
- Truncate SQLite = `DELETE FROM`

## Références archive

- `archive/integrateur-engine/src/connectors/sql.rs`
