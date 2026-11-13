#!/usr/bin/env bash
# FT-20 — scénarios courte : include / exclude / préfixe join (skip si API down).
set -euo pipefail

API="${API:-http://127.0.0.1:8080}"
EMAIL="${EMAIL:-demo@borderflow.local}"
PASS="${PASS:-BorderFlow1!}"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
FIX="$ROOT/tests/campaign/fixtures"
OUT="$ROOT/tests/campaign/out"
REPORT="$ROOT/tests/campaign/last-report-ft20.txt"
: >"$REPORT"
mkdir -p "$FIX" "$OUT"

log() { echo "$*" | tee -a "$REPORT"; }
pass() { log "PASS $1"; }
fail() { log "FAIL $1 — $2"; FAILED=1; }
skip() { log "SKIP $1 — $2"; }

FAILED=0
command -v jq >/dev/null || { echo "jq requis"; exit 1; }

if ! curl -sf --max-time 2 "$API/health" >/dev/null; then
  skip "ft20" "API $API injoignable"
  log "CAMPAGNE FT-20 SKIP"
  exit 0
fi

TOKEN=$(curl -sf "$API/api/auth/login" -H 'Content-Type: application/json' \
  -d "$(jq -n --arg e "$EMAIL" --arg p "$PASS" '{email:$e,password:$p}')" | jq -r .access_token)
AUTH="Authorization: Bearer $TOKEN"
ENV_ID=$(curl -sf "$API/api/environments" -H "$AUTH" | jq -r '.[0].id')
TREE=$(curl -sf "$API/api/environments/$ENV_ID/tree" -H "$AUTH")
PROJ_ID=$(echo "$TREE" | jq -r '.branches[0].projects[0].id')
FOLDER_ID=$(echo "$TREE" | jq -r '.branches[0].projects[0].folders[]? | select(.name=="Campagne FT-20") | .id' | head -1)
if [[ -z "$FOLDER_ID" || "$FOLDER_ID" == "null" ]]; then
  FOLDER_ID=$(curl -sf "$API/api/projects/$PROJ_ID/folders" -H "$AUTH" -H 'Content-Type: application/json' \
    -d '{"name":"Campagne FT-20","description":"FT-20 incoming/join"}' | jq -r .id)
fi

CONN_ID=$(curl -sf "$API/api/environments/$ENV_ID/connections" -H "$AUTH" -H 'Content-Type: application/json' \
  -d "$(jq -n --arg root "$ROOT" --arg n "campagne-ft20-$(date +%s)" \
    '{name:$n, connector_type:"file", config:{root_path:$root}, credentials:{}}')" | jq -r .id)

[[ -f "$FIX/clients_small.csv" ]] || cp "$ROOT/local_connexion_test/clients.csv" "$FIX/clients_small.csv"
SRC="tests/campaign/fixtures/clients_small.csv"
TS=$(date +%s)
fields='[{"name":"id"},{"name":"nom"},{"name":"email"},{"name":"ville"},{"name":"pays"},{"name":"actif"}]'

poll_exec() {
  local id="$1" max="${2:-60}" n=0 status=""
  while (( n < max )); do
    status=$(curl -sf "$API/api/executions/$id" -H "$AUTH" | jq -r .status)
    case "$status" in
      succeeded|failed|cancelled) echo "$status"; return 0 ;;
    esac
    sleep 0.4
    n=$((n + 1))
  done
  echo "$status"
}

create_and_run() {
  local name="$1" graph="$2"
  graph=$(echo "$graph" | jq '
    .nodes = (.nodes | to_entries | map(.value + {
      position: (.value.position // {x: (80 + (.key * 220)), y: 120})
    }))
  ')
  local created fid e
  created=$(curl -sf "$API/api/folders/$FOLDER_ID/flows" -H "$AUTH" -H 'Content-Type: application/json' \
    -d "$(jq -n --arg n "$name" --argjson g "$graph" '{name:$n, description:"FT-20", graph:$g}')")
  fid=$(echo "$created" | jq -r .id)
  curl -sf -X PUT "$API/api/flows/$fid" -H "$AUTH" -H 'Content-Type: application/json' \
    -d "$(jq -n --argjson g "$graph" '{graph:$g}')" >/dev/null
  e=$(curl -sf -X POST "$API/api/flows/$fid/run" -H "$AUTH" -H 'Content-Type: application/json' \
    -d "$(jq -n --argjson g "$graph" '{graph:$g}')" | jq -r .id)
  echo "$e"
}

assert_csv_header() {
  local rel="$1" header="$2"
  local path="$ROOT/$rel"
  [[ -f "$path" ]] || { echo "missing $rel"; return 1; }
  local got
  got=$(head -1 "$path" | tr -d '\r')
  [[ "$got" == "$header" ]] || { echo "header want=$header got=$got"; return 1; }
}

# --- include : id,nom seulement ---
DST_INC="tests/campaign/out/ft20_inc_${TS}.csv"
G_INC=$(jq -n --arg c "$CONN_ID" --arg src "$SRC" --arg dst "$DST_INC" --argjson f "$fields" '
{nodes:[
  {id:"s",type:"source",config:{connection_id:$c,path:$src,format:"csv",separators:["comma","newline"],fields:$f}},
  {id:"p",type:"transform",config:{incoming_mode:"include",incoming_fields:["id","nom"],variables:[]}},
  {id:"y",type:"target",config:{connection_id:$c,path:$dst,format:"csv",separators:["comma","newline"],
    fields:[{name:"id"},{name:"nom"}],
    mappings:[{source:"id",target:"id"},{source:"nom",target:"nom"}]}}
],edges:[{source:"s",target:"p"},{source:"p",target:"y"}]}')
E=$(create_and_run "FT20-inc-$TS" "$G_INC")
ST=$(poll_exec "$E")
if [[ "$ST" == "succeeded" ]] && assert_csv_header "$DST_INC" "id,nom"; then
  pass "include id,nom"
else
  fail "include" "status=$ST"
fi

# --- exclude : retire email ---
DST_EX="tests/campaign/out/ft20_ex_${TS}.csv"
G_EX=$(jq -n --arg c "$CONN_ID" --arg src "$SRC" --arg dst "$DST_EX" --argjson f "$fields" '
{nodes:[
  {id:"s",type:"source",config:{connection_id:$c,path:$src,format:"csv",separators:["comma","newline"],fields:$f}},
  {id:"p",type:"transform",config:{incoming_mode:"exclude",incoming_fields:["email"],variables:[]}},
  {id:"y",type:"target",config:{connection_id:$c,path:$dst,format:"csv",separators:["comma","newline"],
    fields:[{name:"id"},{name:"nom"},{name:"ville"},{name:"pays"},{name:"actif"}],
    mappings:[
      {source:"id",target:"id"},{source:"nom",target:"nom"},{source:"ville",target:"ville"},
      {source:"pays",target:"pays"},{source:"actif",target:"actif"}]}}
],edges:[{source:"s",target:"p"},{source:"p",target:"y"}]}')
E=$(create_and_run "FT20-ex-$TS" "$G_EX")
ST=$(poll_exec "$E")
if [[ "$ST" == "succeeded" ]] && assert_csv_header "$DST_EX" "id,nom,ville,pays,actif"; then
  # email ne doit pas apparaître
  if head -1 "$ROOT/$DST_EX" | grep -q email; then
    fail "exclude" "email encore présent"
  else
    pass "exclude email"
  fi
else
  fail "exclude" "status=$ST"
fi

# --- include vide → failed ---
DST_EMPTY="tests/campaign/out/ft20_empty_${TS}.csv"
G_EMPTY=$(jq -n --arg c "$CONN_ID" --arg src "$SRC" --arg dst "$DST_EMPTY" --argjson f "$fields" '
{nodes:[
  {id:"s",type:"source",config:{connection_id:$c,path:$src,format:"csv",separators:["comma","newline"],fields:$f}},
  {id:"p",type:"transform",config:{incoming_mode:"include",incoming_fields:[],variables:[]}},
  {id:"y",type:"target",config:{connection_id:$c,path:$dst,format:"csv",separators:["comma","newline"],
    fields:[{name:"id"}],mappings:[{source:"id",target:"id"}]}}
],edges:[{source:"s",target:"p"},{source:"p",target:"y"}]}')
E=$(create_and_run "FT20-empty-$TS" "$G_EMPTY")
ST=$(poll_exec "$E")
SUM=$(curl -sf "$API/api/executions/$E" -H "$AUTH" | jq -r .error_summary)
if [[ "$ST" == "failed" ]] && [[ "$SUM" == *"include"* || "$SUM" == *"vide"* || "$SUM" == *"incoming"* ]]; then
  pass "include vide → failed"
else
  fail "include vide" "status=$ST summary=$SUM"
fi

# --- join préfixe on ---
DST_ON="tests/campaign/out/ft20_pref_on_${TS}.csv"
G_ON=$(jq -n --arg c "$CONN_ID" --arg src "$SRC" --arg dst "$DST_ON" '
{nodes:[
  {id:"a",type:"source",config:{label:"Gauche",connection_id:$c,path:$src,format:"csv",separators:["comma","newline"],fields:[{name:"id"},{name:"nom"}]}},
  {id:"b",type:"source",config:{label:"Droit",connection_id:$c,path:$src,format:"csv",separators:["comma","newline"],fields:[{name:"id"},{name:"ville"}]}},
  {id:"j",type:"join",config:{join_type:"inner",left_key:"id",right_key:"id",prefix_right:true,right_prefix:"Droit"}},
  {id:"y",type:"target",config:{connection_id:$c,path:$dst,format:"csv",separators:["comma","newline"],
    fields:[{name:"id"},{name:"nom"},{name:"Droit_ville"}],
    mappings:[{source:"id",target:"id"},{source:"nom",target:"nom"},{source:"Droit_ville",target:"Droit_ville"}]}}
],edges:[
  {source:"a",target:"j",target_port:"left"},
  {source:"b",target:"j",target_port:"right"},
  {source:"j",target:"y"}
]}')
E=$(create_and_run "FT20-pref-on-$TS" "$G_ON")
ST=$(poll_exec "$E")
if [[ "$ST" == "succeeded" ]] && assert_csv_header "$DST_ON" "id,nom,Droit_ville"; then
  pass "join prefix_right on"
else
  fail "prefix on" "status=$ST $(assert_csv_header "$DST_ON" "id,nom,Droit_ville" 2>&1 || true)"
fi

# --- join préfixe off : pas de colonne inventée Droit_* / right_* ---
DST_OFF="tests/campaign/out/ft20_pref_off_${TS}.csv"
G_OFF=$(jq -n --arg c "$CONN_ID" --arg src "$SRC" --arg dst "$DST_OFF" '
{nodes:[
  {id:"a",type:"source",config:{connection_id:$c,path:$src,format:"csv",separators:["comma","newline"],fields:[{name:"id"},{name:"nom"}]}},
  {id:"b",type:"source",config:{connection_id:$c,path:$src,format:"csv",separators:["comma","newline"],fields:[{name:"id"},{name:"ville"}]}},
  {id:"j",type:"join",config:{join_type:"inner",left_key:"id",right_key:"id",prefix_right:false,right_prefix:"Droit"}},
  {id:"y",type:"target",config:{connection_id:$c,path:$dst,format:"csv",separators:["comma","newline"],
    fields:[{name:"id"},{name:"nom"},{name:"ville"}],
    mappings:[{source:"id",target:"id"},{source:"nom",target:"nom"},{source:"ville",target:"ville"}]}}
],edges:[
  {source:"a",target:"j",target_port:"left"},
  {source:"b",target:"j",target_port:"right"},
  {source:"j",target:"y"}
]}')
E=$(create_and_run "FT20-pref-off-$TS" "$G_OFF")
ST=$(poll_exec "$E")
if [[ "$ST" == "succeeded" ]] && assert_csv_header "$DST_OFF" "id,nom,ville"; then
  if head -1 "$ROOT/$DST_OFF" | grep -qE 'Droit_|right_'; then
    fail "prefix off" "préfixe inventé dans header"
  else
    pass "join prefix_right off"
  fi
else
  fail "prefix off" "status=$ST"
fi

if (( FAILED )); then
  log "CAMPAGNE FT-20 KO"
  exit 1
fi
log "CAMPAGNE FT-20 OK"
exit 0
