# FT-27 — Connecteur PostgreSQL

- Statut: ready — **v0**
- Owner: Backend + Frontend
- Liens : [FT-03](03-connections-secrets.md), [FT-06](06-nodes-connectors.md),
  [FT-09](09-security-baseline.md), [catalogue](../catalogue-connecteurs-formats.md)

## Objectif

Lire et écrire des données tabulaires via **PostgreSQL** depuis les nœuds
Source / Cible, avec secrets chiffrés et garde-fous SSRF / SQL.

## Périmètre / Non-objectifs

**In**

- `connector_type: postgresql`
- Test connexion (`SELECT 1`)
- Lecture : `table` (+ `limit`) ou `query` (SELECT/WITH uniquement)
- Écriture : `INSERT` paramétré ; `truncate` optionnel
- UI création connexion + champs IoPanel (pas de path/format fichier)
- Egress hôte (`egress::validate_outbound_host`)

**Out**

- Upsert / ON CONFLICT, pre/post SQL
- MySQL / SQLite / pool long-lived
- Introspection catalogues avancée

## Concepts & modèle de données

### Connexion

```json
{
  "connector_type": "postgresql",
  "config": {
    "host": "db.example.com",
    "port": 5432,
    "database": "app",
    "ssl": "prefer"
  },
  "credentials": { "user": "…", "password": "…" }
}
```

`ssl` : `prefer` | `require` | `disable`.

### Nœud Source / Cible

```json
{
  "connection_id": "…",
  "table": "public.clients",
  "query": null,
  "limit": 1000,
  "truncate": false,
  "fields": [{ "name": "id", "type": "string" }],
  "mappings": [{ "source": "id", "target": "id" }]
}
```

## Contrats

- CRUD connexions inchangé ; `validate_type` accepte `postgresql`
- `POST .../connections/{id}/test`
- `POST .../connections/{id}/read` : body étendu `{ table?, query?, limit? }` → preview rows
- Runner : branche SQL si type postgres (pas `parse_tabular`)

## Règles métier & sécurité

- Identifiants quotés `"schema"."table"` / colonnes
- Valeurs uniquement via binds `$1…`
- Query : refuse hors SELECT/WITH
- SSRF : validation hôte avant connect

## Critères d’acceptation

- [x] Créer connexion PostgreSQL + Test OK
- [x] Source : lire table → schéma / exécution
- [x] Cible : INSERT mappé ; truncate optionnel
- [x] Query non-SELECT → erreur claire
- [x] file/ftp/sftp inchangés

## Décisions figées

- v0 = table/query + INSERT ; pas d’upsert
- Cellules → strings (aligné runner tabulaire)

## Références archive

- `archive/integrateur-engine/src/connectors/sql.rs` (idées SELECT gate / truncate / bind)
