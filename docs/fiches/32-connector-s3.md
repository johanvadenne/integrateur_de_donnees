# FT-32 — Connecteur S3 / object storage

- Statut: ready — **v0**
- Owner: Backend + Frontend
- Liens : [FT-03](03-connections-secrets.md), [FT-06](06-nodes-connectors.md),
  [FT-09](09-security-baseline.md), [FT-22](22-io-formats-connecteur.md),
  [catalogue](../catalogue-connecteurs-formats.md)

## Objectif

Lire / écrire des objets S3 (et compatibles MinIO/R2) comme la famille **fichier**
(path objet + format tabulaire).

## Périmètre

**In** : `endpoint?`, `region`, `bucket`, `force_path_style` ; `access_key`/`secret_key` ;
test HeadBucket ; list / get / put.

**Out** : IAM role, STS, multipart, S3 events.

## Connexion

```json
{ "connector_type": "s3",
  "config": { "bucket", "region", "endpoint?", "force_path_style?" },
  "credentials": { "access_key", "secret_key" } }
```

## Critères

- [x] Créer + Tester (HeadBucket)
- [x] Source get + formats fichier ; Cible put
- [x] SSRF sur endpoint custom
