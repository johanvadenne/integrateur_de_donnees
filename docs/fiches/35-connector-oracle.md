# FT-35 — Connecteur Oracle

- Statut: ready — **v0**
- Owner: Backend + Frontend
- Liens : [FT-27](27-connector-postgresql.md), [FT-09](09-security-baseline.md),
  [catalogue](../catalogue-connecteurs-formats.md)

## Objectif

SQL Oracle aligné sur le contrat table/query/limit/truncate des autres
connecteurs SQL.

## Périmètre

**In** : host, port **1521**, `service_name` ou `sid`, user/password, ssl
simple ; test `SELECT 1 FROM DUAL` ; lecture SELECT/WITH ; INSERT binds ;
truncate = `TRUNCATE TABLE` ; quote `"`.

**Out** : Instant Client packaging Docker prod, wallet/mTLS, upsert, RAC.

## Runtime

- Crate `oracle` derrière feature Cargo `oracle` (défaut = stub message clair).
- Appels sync via `spawn_blocking`.
- Dépendance hôte : **Oracle Instant Client** pour le runtime réel
  (`cargo build -p borderflow-api --features oracle`).
- Smoke optionnel : `BORDERFLOW_ORACLE_SMOKE=1`.

## Critères

- [x] Sanitize + IoPanel `isSql`
- [x] Stub sans Instant Client ; feature native documentée
- [x] Tests quote / gate SELECT
