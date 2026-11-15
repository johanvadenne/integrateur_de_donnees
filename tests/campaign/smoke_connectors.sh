#!/usr/bin/env bash
# FT-65 — lance les smokes cargo skippable si BORDERFLOW_*_SMOKE=1
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
API_DIR="$ROOT/api"
export TMPDIR="${TMPDIR:-$ROOT/.tmp/tmp}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/.tmp/target}"
mkdir -p "$TMPDIR" "$CARGO_TARGET_DIR" 2>/dev/null || true

cd "$API_DIR"
FILTERS=()
add() {
  local var="$1" filter="$2"
  if [[ "${!var:-}" == "1" ]]; then
    FILTERS+=("$filter")
    echo "SMOKE ON $var → $filter"
  else
    echo "SKIP $var (set =1 to run)"
  fi
}

add BORDERFLOW_GCS_SMOKE gcs::
add BORDERFLOW_SNOWFLAKE_SMOKE snowflake::
add BORDERFLOW_BIGQUERY_SMOKE bigquery::
add BORDERFLOW_KAFKA_SMOKE kafka::
add BORDERFLOW_RABBITMQ_SMOKE rabbitmq::
add BORDERFLOW_OPENSEARCH_SMOKE opensearch::
add BORDERFLOW_CASSANDRA_SMOKE cassandra::
add BORDERFLOW_NEO4J_SMOKE neo4j::
add BORDERFLOW_HTTP_SMOKE http::
add BORDERFLOW_DYNAMODB_SMOKE dynamodb::
add BORDERFLOW_REDSHIFT_SMOKE redshift::
add BORDERFLOW_ATHENA_SMOKE athena::
add BORDERFLOW_AZURE_BLOB_SMOKE azure_blob::
add BORDERFLOW_AZURE_SQL_SMOKE azure_sql::
add BORDERFLOW_IMAP_SMOKE imap::
add BORDERFLOW_SMTP_SMOKE smtp::

if [[ ${#FILTERS[@]} -eq 0 ]]; then
  echo "Aucun smoke activé — ex. BORDERFLOW_KAFKA_SMOKE=1 $0"
  exit 0
fi

FAILED=0
for f in "${FILTERS[@]}"; do
  echo "=== cargo test $f ==="
  if ! cargo test --bin borderflow-api "$f" -- --nocapture; then
    FAILED=1
  fi
done
if [[ "$FAILED" -eq 0 ]]; then
  echo "SMOKES OK"
else
  echo "SMOKES KO"
  exit 1
fi
