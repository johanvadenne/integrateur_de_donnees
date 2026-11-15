# FT-36 — Durcir connecteurs & triggers

- Statut: ready — **v0**
- Owner: Backend + QA
- Liens : [FT-32](32-connector-s3.md) … [FT-35](35-connector-oracle.md),
  [FT-07](07-execution-ops.md), [FT-34](34-webhook-inbound.md)

## Objectif

Corriger le CHECK `executions.trigger` pour `webhook` (et garder `schedule`) ;
documenter les smokes env des connecteurs récents.

## Périmètre

**In** : migration trigger ; `ExecutionTrigger` FE ; notes smoke
`BORDERFLOW_S3_SMOKE`, `BORDERFLOW_HTTP_OAUTH_SMOKE`, webhook round-trip manuel,
`BORDERFLOW_ORACLE_SMOKE` + feature Instant Client.

**Out** : image Docker Instant Client prod, campagne FT-15 étendue.

## Critères

- [x] INSERT execution `trigger=webhook` accepté
- [x] Types FE alignés (`webhook`)
- [x] Fiche + catalogue / FT-24
