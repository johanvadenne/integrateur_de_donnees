# FT-37 — Connecteur GCS

- Statut: ready — **v0**
- Owner: Backend + Frontend
- Liens : [FT-32](32-connector-s3.md), [catalogue](../catalogue-connecteurs-formats.md)

## Objectif

Object storage Google Cloud (famille fichier) via JSON API + SA JWT.

## Critères

- [x] `gcs` sanitize + test / list / get / put
- [x] `FORMATS_BY_CONNECTOR.gcs = FILE_FAMILY`
- [x] Smoke `BORDERFLOW_GCS_SMOKE`
