#!/usr/bin/env bash
# Smoke FT-09 : auth + 404 cross-tenant + egress (via test connexion FTP loopback).
# SKIP propre si API down.
set -euo pipefail

API="${API:-http://127.0.0.1:8080}"
EMAIL="${EMAIL:-demo@borderflow.local}"
PASS="${PASS:-BorderFlow1!}"
REPORT="$(cd "$(dirname "$0")" && pwd)/ft09-last-report.txt"
: >"$REPORT"
log() { echo "$*" | tee -a "$REPORT"; }
pass() { log "PASS $1"; }
fail() { log "FAIL $1 — $2"; FAILED=1; }
skip() { log "SKIP $1 — $2"; }

FAILED=0
command -v jq >/dev/null || { echo "jq requis"; exit 1; }

if ! curl -sf -m 2 "$API/health" >/dev/null; then
  skip "health" "API inaccessible ($API)"
  exit 0
fi
pass "health"

LOGIN=$(curl -sf "$API/api/auth/login" -H 'Content-Type: application/json' \
  -d "$(jq -n --arg e "$EMAIL" --arg p "$PASS" '{email:$e,password:$p}')") || {
  fail "login" "échec"
  exit 1
}
TOKEN=$(echo "$LOGIN" | jq -r .access_token)
AUTH="Authorization: Bearer $TOKEN"
pass "login"

ENV_ID=$(curl -sf "$API/api/environments" -H "$AUTH" | jq -r '.[0].id')
[[ -n "$ENV_ID" && "$ENV_ID" != "null" ]] || { fail "env" "aucun environnement"; exit 1; }

# UUID aléatoire hors tenant → 404 (pas 401)
FAKE=$(cat /proc/sys/kernel/random/uuid 2>/dev/null || uuidgen)
CODE=$(curl -s -o /tmp/bf-ft09-body.json -w '%{http_code}' \
  "$API/api/environments/$ENV_ID/connections/$FAKE" -H "$AUTH")
if [[ "$CODE" == "404" ]]; then
  pass "connection_cross_id_404"
else
  fail "connection_cross_id_404" "attendu 404, reçu $CODE $(cat /tmp/bf-ft09-body.json)"
fi

# Egress : tentative FTP loopback doit échouer (sauf ALLOW_PRIVATE_EGRESS)
# On crée une connexion puis test — le test doit renvoyer ok:false / message SSRF.
CONN=$(curl -sf "$API/api/environments/$ENV_ID/connections" -H "$AUTH" \
  -H 'Content-Type: application/json' \
  -d "$(jq -n '{
    name: ("ft09-ssrf-" + (now|tostring)),
    connector_type: "ftp",
    config: {host:"127.0.0.1", port:21, allow_plaintext:true},
    credentials: {user:"u", password:"p"}
  }')") || {
  fail "create_ftp" "création connexion"
  exit 1
}
CONN_ID=$(echo "$CONN" | jq -r .id)
TEST=$(curl -s -X POST "$API/api/environments/$ENV_ID/connections/$CONN_ID/test" -H "$AUTH" || true)
MSG=$(echo "$TEST" | jq -r '.message // empty')
OK=$(echo "$TEST" | jq -r '.ok // empty')
# Accepte TestResult {ok:false} ou ErrorBody {message} — l’essentiel est le refus SSRF.
if echo "$MSG$TEST" | grep -qiE 'SSRF|non publique interdite'; then
  pass "egress_ftp_loopback_denied"
elif [[ "${ALLOW_PRIVATE_EGRESS:-}" =~ ^(1|true|yes|on)$ ]]; then
  skip "egress_ftp_loopback_denied" "ALLOW_PRIVATE_EGRESS actif"
else
  fail "egress_ftp_loopback_denied" "attendu refus SSRF, reçu ok=$OK msg=$MSG body=$TEST"
fi

# Cleanup best-effort
curl -sf -X DELETE "$API/api/environments/$ENV_ID/connections/$CONN_ID" -H "$AUTH" >/dev/null || true

if (( FAILED )); then
  log "RESULT FAIL"
  exit 1
fi
log "RESULT OK"
exit 0
