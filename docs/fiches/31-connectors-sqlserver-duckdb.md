# FT-31 — Connecteurs SQL Server + DuckDB

- Statut: ready — **v0**
- Owner: Backend + Frontend
- Liens : [FT-03](03-connections-secrets.md), [FT-06](06-nodes-connectors.md),
  [FT-09](09-security-baseline.md), [FT-27](27-connector-postgresql.md),
  [FT-29](29-connectors-mysql-sqlite.md), [catalogue](../catalogue-connecteurs-formats.md)

## Objectif

Lire et écrire des données tabulaires via **SQL Server** (TDS / tiberius) et
**DuckDB** (fichier), même contrat nœud que PostgreSQL / MySQL / SQLite.

## Périmètre / Non-objectifs

**In**

| Type | Test | Lecture | Écriture |
|------|------|---------|----------|
| `sqlserver` | `SELECT 1` | table → `SELECT TOP n` / SELECT·WITH | INSERT `@P1…` ; TRUNCATE |
| `duckdb` | `SELECT 1` | table / SELECT·WITH + limit | INSERT `?` ; DELETE FROM (truncate) |

**Out**

- Upsert, Windows integrated auth, Azure AD, MotherDuck distant, CDC, pool long-lived

## Concepts & modèle de données

### Connexions

```json
{ "connector_type": "sqlserver",
  "config": { "host", "port": 1433, "database", "ssl": "prefer|require|disable" },
  "credentials": { "user", "password" } }

{ "connector_type": "duckdb",
  "config": { "path": "/abs/path/to.duckdb" } }
```

### Nœud Source / Cible

```json
{ "connection_id", "table", "query", "limit", "truncate", "fields", "mappings" }
```

## Contrats

- `validate_type` : `sqlserver` | `duckdb`
- `POST .../test`, `POST .../read` (table/query/limit)
- Runner branche SQL (pas `parse_tabular`)

## Règles métier & sécurité

- SQL Server : egress hôte ; quote `[ident]` ; binds `@Pn`
  - ssl `require` : chiffrement sans trust aveugle
  - ssl `prefer` : chiffrement + `trust_cert` (self-host / lab)
  - ssl `disable` : lab uniquement
- DuckDB : chemin absolu ; pas de secrets ; binds `?` ; sync via `spawn_blocking`
- Query : SELECT/WITH uniquement

## Critères d’acceptation

- [x] Créer + Tester SQL Server et DuckDB
- [x] Source : table → schéma / preview
- [x] Cible : INSERT (+ truncate)
- [x] Query non-SELECT → erreur
- [x] Autres connecteurs inchangés

## Décisions figées

- Driver SQL Server : **tiberius** (sqlx sans MSSQL open-source)
- Truncate DuckDB = `DELETE FROM`
- Type unique `sqlserver` (couvre Azure SQL wire-compatible)

## Références archive

- `archive/integrateur-engine/src/connectors/mssql.rs` (leçons ; pas de trust_cert inconditionnel)
