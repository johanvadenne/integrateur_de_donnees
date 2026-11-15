# FT-44 — Format Avro

- Statut: ready — **v0**
- Owner: Backend + Frontend
- Liens : [FT-22](22-io-formats-connecteur.md), [catalogue](../catalogue-connecteurs-formats.md)

## Objectif

Lecture / écriture tabulaire Avro (`records` → `Vec<Vec<String>>`) pour la file-family.

## Critères

- [x] `avro` dans `api/src/tabular.rs` (parse + encode) via `apache-avro`
- [x] `avro` dans `FORMATS_BY_CONNECTOR` file-family (frontend)
- [x] Test unitaire roundtrip Avro

## Hors scope

Schema Registry, logical types avancés.
