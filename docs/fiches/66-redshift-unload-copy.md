# FT-66 — Redshift UNLOAD / COPY

- Statut: ready — **v0**
- Owner: Backend
- Liens : [FT-59](59-connector-redshift.md), [FT-32](32-connector-s3.md)

## Critères

- [x] Mode `unload` Source → UNLOAD CSV S3 + relecture
- [x] Mode `copy` Cible → COPY depuis `s3_path`
- [x] `iam_role` ou access/secret keys
- [x] IoPanel modes
