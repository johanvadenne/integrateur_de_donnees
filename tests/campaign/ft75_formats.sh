#!/usr/bin/env bash
# FT-75 — file→tabular local (csv / parquet / avro) via cargo unit tests + fixtures
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
REPORT="${REPORT:-$ROOT/tests/campaign/last-report-ft75.txt}"
export TMPDIR="${TMPDIR:-$ROOT/.tmp/tmp}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/.tmp/target}"
mkdir -p "$TMPDIR" "$CARGO_TARGET_DIR" "$ROOT/tests/campaign/fixtures" 2>/dev/null || true

: > "$REPORT"
pass() { echo "PASS $1" | tee -a "$REPORT"; }
fail() { echo "FAIL $1 — $2" | tee -a "$REPORT"; FAILED=1; }
FAILED=0

cd "$ROOT/api"

echo "=== FT-75 round-trip formats ===" | tee -a "$REPORT"
if cargo test --bin borderflow-api ft75_format_families -- --nocapture; then
  pass "ft75_format_families"
else
  fail "ft75_format_families" "cargo test"
fi

if [[ "$FAILED" -eq 0 ]]; then
  echo "CAMPAGNE FT75 OK" | tee -a "$REPORT"
else
  echo "CAMPAGNE FT75 KO" | tee -a "$REPORT"
  exit 1
fi
