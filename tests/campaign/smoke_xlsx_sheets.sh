#!/usr/bin/env bash
# Smoke FT-22 — listage feuilles xlsx via POST .../connections/{id}/sheets
set -euo pipefail

API="${API:-http://127.0.0.1:8080}"
EMAIL="${EMAIL:-demo@borderflow.local}"
PASS="${PASS:-BorderFlow1!}"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
FIX="$ROOT/tests/campaign/fixtures/multi_sheets_test.xlsx"

command -v jq >/dev/null || { echo "jq requis"; exit 1; }
[[ -f "$FIX" ]] || { echo "fixture manquante: $FIX"; exit 1; }

login() {
  curl -sf "$API/api/auth/login" -H 'Content-Type: application/json' \
    -d "$(jq -n --arg e "$EMAIL" --arg p "$PASS" '{email:$e,password:$p}')"
}

TOKEN=$(login | jq -r .access_token)
[[ -n "$TOKEN" && "$TOKEN" != "null" ]] || { echo "login échoué"; exit 1; }
AUTH="Authorization: Bearer $TOKEN"

ENV_ID=$(curl -sf "$API/api/environments" -H "$AUTH" | jq -r '.[0].id')
CONN_ID=$(curl -sf "$API/api/environments/$ENV_ID/connections" -H "$AUTH" -H 'Content-Type: application/json' \
  -d "$(jq -n --arg root "$ROOT" --arg n "smoke-xlsx-sheets-$(date +%s)" \
    '{name:$n, connector_type:"file", config:{root_path:$root}, credentials:{}}')" | jq -r .id)

REL="tests/campaign/fixtures/multi_sheets_test.xlsx"
RESP=$(curl -sf -X POST "$API/api/environments/$ENV_ID/connections/$CONN_ID/sheets" \
  -H "$AUTH" -H 'Content-Type: application/json' \
  -d "$(jq -n --arg p "$REL" '{path:$p}')")

echo "$RESP" | jq -e '.sheets | type == "array"' >/dev/null
COUNT=$(echo "$RESP" | jq '.sheets | length')
HAS_CLIENTS=$(echo "$RESP" | jq -r '.sheets | index("clients")')
HAS_CMDS=$(echo "$RESP" | jq -r '.sheets | index("commandes")')

if [[ "$COUNT" -lt 3 || "$HAS_CLIENTS" == "null" || "$HAS_CMDS" == "null" ]]; then
  echo "FAIL sheets: $RESP"
  exit 1
fi

# mauvaise route / fichier → 400
CODE=$(curl -s -o /tmp/sheets_bad.json -w '%{http_code}' -X POST \
  "$API/api/environments/$ENV_ID/connections/$CONN_ID/sheets" \
  -H "$AUTH" -H 'Content-Type: application/json' \
  -d '{"path":"tests/campaign/fixtures/clients_small.csv"}')
if [[ "$CODE" != "400" ]]; then
  echo "FAIL expected 400 for non-xlsx, got $CODE"
  cat /tmp/sheets_bad.json
  exit 1
fi

echo "PASS smoke_xlsx_sheets ($COUNT feuilles : $(echo "$RESP" | jq -c .sheets))"
