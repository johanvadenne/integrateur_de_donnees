# Campagne FT-15 / FT-16 (P3)

Prérequis : API `:8080`, engine gRPC (filtre/script), front `:5173` (smoke UI),
`jq`, Python 3.

```bash
./tests/campaign/gen_volume.sh   # 10k + ~25 Mo
./tests/campaign/run_ft15.sh
# SKIP_UI=1 ./tests/campaign/run_ft15.sh
./tests/campaign/ft20_incoming.sh   # include / exclude / préfixe (skip si API down)
```

Comptes : `demo@borderflow.local` (admin) · `viewer@borderflow.local` (lecture)  
Flux : dossier **Campagne FT-15** (+ **Campagne FT-20** pour `ft20_incoming.sh`)  
Rapport : `last-report.txt` · `last-report-ft20.txt` · sorties : `out/` · fixtures : `fixtures/`

## Blocs

| ID | Contenu |
|----|---------|
| S1–S2 | Happy filter/transform + join (CSV) |
| MOD-* | sort / aggregate / dedupe / switch / if_else |
| E_* | taxonomie erreurs |
| **P3** | filter + script **JS / Python / Rust** (ok + fail) ; csv→jsonl |
| S6 | cancel sur gros volume |
| S7–S10 | N runs, parallèle, Viewer, volume 10k |
| Smoke UI | optionnel |
| **FT-20** | `ft20_incoming.sh` — include / exclude / include vide / préfixe on|off |

Lire `last-report.txt` : chaque ligne `PASS` / `FAIL` / `SKIP`, fin
`CAMPAGNE OK` ou `CAMPAGNE KO`.

## Smokes connecteurs (env, skippable)

Exécutés via `cargo test` dans `api/` quand la var `=1` :

| Var | Connecteur |
|-----|------------|
| `BORDERFLOW_GCS_SMOKE` | GCS |
| `BORDERFLOW_SNOWFLAKE_SMOKE` | Snowflake |
| `BORDERFLOW_BIGQUERY_SMOKE` | BigQuery |
| `BORDERFLOW_KAFKA_SMOKE` + `BORDERFLOW_KAFKA_BROKERS` | Kafka |
| `BORDERFLOW_RABBITMQ_SMOKE` | RabbitMQ |
| `BORDERFLOW_OPENSEARCH_SMOKE` | OpenSearch |
| `BORDERFLOW_CASSANDRA_SMOKE` | Cassandra |
| `BORDERFLOW_NEO4J_SMOKE` + `BORDERFLOW_NEO4J_PASSWORD` | Neo4j |
| `BORDERFLOW_HTTP_SMOKE` | HTTP |

Checklist manuelle post-campagne : `/ops/schedules` (pause/activer), webhook HMAC
(`X-BorderFlow-Signature`), GraphQL query Source, `/ops/webhook-events`,
`/ops/schema-registry`, `/ops/alerts`, Slack Events URL, Redshift UNLOAD doc.

### Helper FT-65 / FT-75

```bash
# Active uniquement les smokes désirés, puis :
BORDERFLOW_KAFKA_SMOKE=1 ./tests/campaign/smoke_connectors.sh

# Familles formats locales (csv/parquet/avro) :
./tests/campaign/ft75_formats.sh
```

Le script smokes appelle `cargo test` filtrés ; sans aucune var `=1` → exit 0 (SKIP).
Vars ajoutées FT-75+ : `BORDERFLOW_AZURE_BLOB_SMOKE`, `BORDERFLOW_AZURE_SQL_SMOKE`,
`BORDERFLOW_IMAP_SMOKE`, `BORDERFLOW_SMTP_SMOKE`.
