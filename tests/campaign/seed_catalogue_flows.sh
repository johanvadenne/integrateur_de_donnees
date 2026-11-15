#!/usr/bin/env bash
# Seed un dossier « Catalogue connecteurs & formats » avec :
#  - 1 flux par format fichier (file → file)
#  - 1 flux par connecteur (source → cible fichier CSV)
#  - 1 flux modules (filter / transform / sort / …)
set -euo pipefail

API="${API:-http://127.0.0.1:8080}"
EMAIL="${EMAIL:-demo@borderflow.local}"
PASS="${PASS:-BorderFlow1!}"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
FOLDER_NAME="${FOLDER_NAME:-Catalogue connecteurs & formats}"
FIX_REL="tests/campaign/fixtures/catalogue"
OUT_REL="tests/campaign/out/catalogue"
TS="$(date +%Y%m%d-%H%M%S)"

command -v jq >/dev/null || { echo "jq requis"; exit 1; }

login() {
  curl -sf "$API/api/auth/login" -H 'Content-Type: application/json' \
    -d "$(jq -n --arg e "$EMAIL" --arg p "$PASS" '{email:$e,password:$p}')"
}

TOKEN=$(login | jq -r .access_token)
AUTH="Authorization: Bearer $TOKEN"
ENV_ID=$(curl -sf "$API/api/environments" -H "$AUTH" | jq -r '.[0].id')
TREE=$(curl -sf "$API/api/environments/$ENV_ID/tree" -H "$AUTH")
PROJ_ID=$(echo "$TREE" | jq -r '.branches[0].projects[0].id')

FOLDER_ID=$(echo "$TREE" | jq -r --arg n "$FOLDER_NAME" \
  '.branches[0].projects[0].folders[]? | select(.name==$n) | .id' | head -1)
if [[ -z "$FOLDER_ID" || "$FOLDER_ID" == "null" ]]; then
  FOLDER_ID=$(curl -sf "$API/api/projects/$PROJ_ID/folders" -H "$AUTH" \
    -H 'Content-Type: application/json' \
    -d "$(jq -n --arg n "$FOLDER_NAME" \
      '{name:$n, description:"Tous les connecteurs et formats livrés (seed catalogue)"}')" \
    | jq -r .id)
fi
echo "env=$ENV_ID project=$PROJ_ID folder=$FOLDER_ID ($FOLDER_NAME)"

# --- helpers ---
list_conns() {
  curl -sf "$API/api/environments/$ENV_ID/connections" -H "$AUTH"
}

find_conn_id() {
  local name="$1"
  list_conns | jq -r --arg n "$name" '
    (if type=="array" then . else .items // .connections // [] end)
    | .[]? | select(.name==$n) | .id' | head -1
}

ensure_conn() {
  local name="$1" ctype="$2" config="$3" creds="$4"
  local existing id body resp code payload
  existing=$(find_conn_id "$name")
  if [[ -n "$existing" && "$existing" != "null" ]]; then
    echo "$existing"
    return 0
  fi
  body=$(jq -nc --arg n "$name" --arg t "$ctype" --argjson c "$config" --argjson r "$creds" \
    '{name:$n, connector_type:$t, config:$c, credentials:$r}')
  resp=$(curl -sS -w '\n%{http_code}' "$API/api/environments/$ENV_ID/connections" -H "$AUTH" \
    -H 'Content-Type: application/json' -d "$body")
  code="${resp##*$'\n'}"
  payload="${resp%$'\n'*}"
  if [[ "$code" == "409" ]]; then
    existing=$(find_conn_id "$name")
    if [[ -n "$existing" && "$existing" != "null" ]]; then
      echo "$existing"
      return 0
    fi
    # conflit de nom partiel → suffixe unique
    name="${name}-${TS}"
    body=$(jq -nc --arg n "$name" --arg t "$ctype" --argjson c "$config" --argjson r "$creds" \
      '{name:$n, connector_type:$t, config:$c, credentials:$r}')
    resp=$(curl -sS -w '\n%{http_code}' "$API/api/environments/$ENV_ID/connections" -H "$AUTH" \
      -H 'Content-Type: application/json' -d "$body")
    code="${resp##*$'\n'}"
    payload="${resp%$'\n'*}"
  fi
  if [[ "$code" != "200" && "$code" != "201" ]]; then
    echo "ensure_conn $name ($ctype) HTTP $code: $payload" >&2
    return 1
  fi
  id=$(echo "$payload" | jq -r .id)
  if [[ -z "$id" || "$id" == "null" ]]; then
    echo "ensure_conn $name: pas d'id — $payload" >&2
    return 1
  fi
  echo "$id"
}

create_flow() {
  local name="$1" desc="$2" graph="$3"
  graph=$(echo "$graph" | jq '
    .nodes = (.nodes | to_entries | map(.value + {
      position: (.value.position // {x: (80 + (.key * 240)), y: (120 + ((.key % 2) * 160))})
    }))
  ')
  local created fid
  # remplace si même nom
  local old
  old=$(curl -sf "$API/api/folders/$FOLDER_ID/flows" -H "$AUTH" \
    | jq -r --arg n "$name" '.[] | select(.name==$n) | .id' | head -1 || true)
  if [[ -n "${old:-}" && "$old" != "null" ]]; then
    curl -sf -X DELETE "$API/api/flows/$old" -H "$AUTH" >/dev/null || true
  fi
  created=$(curl -sf "$API/api/folders/$FOLDER_ID/flows" -H "$AUTH" \
    -H 'Content-Type: application/json' \
    -d "$(jq -n --arg n "$name" --arg d "$desc" --argjson g "$graph" \
      '{name:$n, description:$d, graph:$g}')")
  fid=$(echo "$created" | jq -r .id)
  curl -sf -X PUT "$API/api/flows/$fid" -H "$AUTH" -H 'Content-Type: application/json' \
    -d "$(jq -n --argjson g "$graph" '{graph:$g}')" >/dev/null
  echo "$fid"
}

FIELDS='[{"name":"id"},{"name":"nom"},{"name":"email"},{"name":"ville"},{"name":"pays"},{"name":"actif"}]'
MAPPINGS='[{"source":"id","target":"id"},{"source":"nom","target":"nom"},{"source":"email","target":"email"},{"source":"ville","target":"ville"},{"source":"pays","target":"pays"},{"source":"actif","target":"actif"}]'

SA_JSON='{"type":"service_account","project_id":"demo","private_key_id":"x","private_key":"-----BEGIN PRIVATE KEY-----\nMIIEowIBADANBgkqhkiG9w0BAQEFAASCBKcwggSjAgEAAoIBAQC0\n-----END PRIVATE KEY-----\n","client_email":"demo@demo.iam.gserviceaccount.com","client_id":"1","token_uri":"https://oauth2.googleapis.com/token"}'

echo "=== connexions stub ==="
FILE_CONN=$(ensure_conn "cat-file" "file" \
  "$(jq -n --arg r "$ROOT" '{root_path:$r}')" '{}')
echo "file=$FILE_CONN"

SQLITE_PATH="$ROOT/.tmp/catalogue_sqlite.db"
DUCK_PATH="$ROOT/.tmp/catalogue_duckdb.duckdb"
: >"$SQLITE_PATH" 2>/dev/null || true
touch "$SQLITE_PATH" "$DUCK_PATH"

declare -A CONN_IDS
CONN_IDS[file]="$FILE_CONN"

add_conn() {
  local key="$1"
  shift
  local id
  if ! id=$(ensure_conn "$@"); then
    echo "FAIL connexion $key" >&2
    exit 1
  fi
  CONN_IDS[$key]="$id"
  echo "  $key=$id"
}

host_cfg() {
  local port="$1"
  local extra="{}"
  if [[ -n "${2:-}" ]]; then
    extra="$2"
  fi
  jq -nc --argjson p "$port" --argjson e "$extra" \
    '{host:"127.0.0.1", port:$p, allow_insecure_host_key:true, allow_plaintext:true, ssl:"disable"} + $e'
}

CREDS_DEMO='{"user":"demo","password":"demo"}'

add_conn ftp "cat-ftp" ftp "$(host_cfg 21 '{}')" "$CREDS_DEMO"
add_conn sftp "cat-sftp" sftp "$(host_cfg 22 '{}')" "$CREDS_DEMO"
add_conn postgresql "cat-postgresql" postgresql "$(host_cfg 5432 '{"database":"borderflow"}')" "$CREDS_DEMO"
add_conn mysql "cat-mysql" mysql "$(host_cfg 3306 '{"database":"demo"}')" "$CREDS_DEMO"
add_conn sqlserver "cat-sqlserver" sqlserver "$(host_cfg 1433 '{"database":"master"}')" "$CREDS_DEMO"
add_conn azure_sql "cat-azure-sql" azure_sql "$(host_cfg 1433 '{"database":"demo"}')" "$CREDS_DEMO"
add_conn oracle "cat-oracle" oracle "$(host_cfg 1521 '{"service_name":"ORCLPDB1","ssl":"prefer"}')" "$CREDS_DEMO"
add_conn mongodb "cat-mongodb" mongodb "$(host_cfg 27017 '{"database":"demo"}')" "$CREDS_DEMO"
add_conn redis "cat-redis" redis '{"host":"127.0.0.1","port":6379,"db":0}' '{"password":""}'
add_conn elasticsearch "cat-elasticsearch" elasticsearch "$(host_cfg 9200 '{"ssl":"disable"}')" "$CREDS_DEMO"
add_conn opensearch "cat-opensearch" opensearch "$(host_cfg 9200 '{"ssl":"disable"}')" "$CREDS_DEMO"
add_conn cassandra "cat-cassandra" cassandra "$(host_cfg 9042 '{"keyspace":"demo"}')" "$CREDS_DEMO"
add_conn neo4j "cat-neo4j" neo4j "$(host_cfg 7687 '{}')" "$CREDS_DEMO"
add_conn imap "cat-imap" imap "$(host_cfg 993 '{}')" "$CREDS_DEMO"
add_conn smtp "cat-smtp" smtp "$(host_cfg 587 '{}')" "$CREDS_DEMO"
add_conn redshift "cat-redshift" redshift "$(host_cfg 5439 '{"database":"dev"}')" "$CREDS_DEMO"

add_conn sqlite "cat-sqlite" sqlite "$(jq -n --arg p "$SQLITE_PATH" '{path:$p}')" '{}'
add_conn duckdb "cat-duckdb" duckdb "$(jq -n --arg p "$DUCK_PATH" '{path:$p}')" '{}'

add_conn s3 "cat-s3" s3 \
  '{"bucket":"borderflow-demo","region":"us-east-1","force_path_style":true,"endpoint":"https://example.com"}' \
  '{"access_key":"demo","secret_key":"demo"}'
add_conn gcs "cat-gcs" gcs \
  '{"bucket":"borderflow-demo","project_id":"demo"}' \
  "$(jq -nc --arg sa "$SA_JSON" '{service_account_json:$sa}')"
add_conn azure_blob "cat-azure-blob" azure_blob \
  '{"account":"borderflowdemo","container":"demo"}' \
  '{"account_key":"dGVzdA=="}'
add_conn snowflake "cat-snowflake" snowflake \
  '{"account":"xy12345","warehouse":"COMPUTE_WH","database":"DEMO","schema":"PUBLIC"}' \
  "$CREDS_DEMO"
add_conn bigquery "cat-bigquery" bigquery \
  '{"project_id":"demo","dataset":"demo"}' \
  "$(jq -nc --arg sa "$SA_JSON" '{service_account_json:$sa}')"
add_conn http "cat-http" http \
  '{"base_url":"https://example.com","auth":"none","test_path":"/"}' '{}'
add_conn graphql "cat-graphql" graphql \
  '{"endpoint":"https://example.com/graphql"}' '{}'
add_conn gremlin "cat-gremlin" gremlin \
  '{"endpoint":"https://example.com:8182/gremlin"}' "$CREDS_DEMO"
add_conn kafka "cat-kafka" kafka \
  '{"brokers":"127.0.0.1:9092","topic":"demo"}' '{}'
add_conn rabbitmq "cat-rabbitmq" rabbitmq \
  '{"host":"127.0.0.1","port":5672,"vhost":"/","queue":"demo"}' "$CREDS_DEMO"
add_conn databricks "cat-databricks" databricks \
  '{"host":"https://example.databricks.com","warehouse_id":"abc"}' \
  '{"token":"demo-token"}'
add_conn salesforce "cat-salesforce" salesforce \
  '{"instance_url":"https://example.my.salesforce.com"}' \
  '{"token":"demo-token"}'
add_conn hubspot "cat-hubspot" hubspot \
  '{"base_url":"https://api.hubapi.com"}' '{"token":"demo-token"}'
add_conn slack "cat-slack" slack \
  '{"channel":"C00000000"}' '{"token":"xoxb-demo"}'
add_conn athena "cat-athena" athena \
  '{"region":"eu-west-1","database":"demo","output_location":"s3://borderflow-demo/athena/"}' \
  '{"access_key":"demo","secret_key":"demo"}'
add_conn dynamodb "cat-dynamodb" dynamodb \
  '{"region":"eu-west-1","table":"demo"}' \
  '{"access_key":"demo","secret_key":"demo"}'

CREATED=0

# --- formats (file) ---
# ext | format | read? | write? | src_extra_json | tgt_extra_json
FORMATS=(
  'csv|csv|1|1|{"separators":["comma","newline"]}|{"separators":["comma","newline"]}'
  'tsv|tsv|1|1|{}|{}'
  'json|json|1|1|{}|{}'
  'jsonl|jsonl|1|1|{}|{}'
  'raw|raw|1|1|{"separators":["comma","newline"]}|{"separators":["comma","newline"]}'
  'xlsx|xlsx|1|1|{"sheet":"Sheet1"}|{"sheet":"Sheet1"}'
  'xls|xls|1|0|{"sheet":"Sheet1"}|{}'
  'ods|ods|1|0|{"sheet":"Sheet1"}|{}'
  'xml|xml|1|1|{"xml_row_tag":"row"}|{"xml_row_tag":"row"}'
  'yaml|yaml|1|1|{}|{}'
  'toml|toml|1|1|{}|{}'
  'ini|ini|1|1|{}|{}'
  'md|md|1|1|{}|{}'
  'fixed|fixed|1|1|{"fixed_widths":[2,8,2]}|{"fixed_widths":[2,8,2]}'
  'html|html|1|0|{"html_table_index":0}|{}'
  'parquet|parquet|1|1|{}|{}'
  'avro|avro|1|1|{}|{}'
  'pdf|pdf|0|1|{}|{}'
  'delta|delta|1|1|{}|{}'
  'iceberg|iceberg|1|1|{}|{}'
)

echo "=== flux formats (file) ==="
for entry in "${FORMATS[@]}"; do
  IFS='|' read -r ext fmt can_read can_write src_extra tgt_extra <<<"$entry"
  src_path="$FIX_REL/sample.$ext"
  # fallbacks when binary fixture manquante
  if [[ ! -f "$ROOT/$src_path" ]]; then
    if [[ "$fmt" == "xls" || "$fmt" == "ods" ]]; then
      src_path="$FIX_REL/sample.xlsx"
    elif [[ "$fmt" == "parquet" || "$fmt" == "avro" || "$fmt" == "delta" || "$fmt" == "iceberg" ]]; then
      src_path="$FIX_REL/sample.csv"
    elif [[ "$fmt" == "pdf" ]]; then
      src_path="$FIX_REL/sample.csv"
    fi
  fi
  dst_path="$OUT_REL/fmt_${fmt}_out.$ext"
  [[ "$fmt" == "pdf" ]] && dst_path="$OUT_REL/fmt_pdf_out.pdf"
  [[ "$can_write" == "0" ]] && dst_path="$OUT_REL/fmt_${fmt}_to_csv.csv"

  src_cfg=$(jq -n --arg c "$FILE_CONN" --arg p "$src_path" --arg f "$fmt" --argjson fields "$FIELDS" \
    --argjson x "$src_extra" \
    '{connection_id:$c, path:$p, format:$f, fields:$fields} + $x')
  tgt_fmt="$fmt"
  tgt_fields="$FIELDS"
  tgt_map="$MAPPINGS"
  if [[ "$can_write" == "0" ]]; then
    tgt_fmt="csv"
  fi
  if [[ "$can_read" == "0" ]]; then
    # pdf write-only : csv → pdf
    src_cfg=$(jq -n --arg c "$FILE_CONN" --arg p "$FIX_REL/sample.csv" --argjson fields "$FIELDS" \
      '{connection_id:$c, path:$p, format:"csv", separators:["comma","newline"], fields:$fields}')
    tgt_fmt="pdf"
  fi
  tgt_cfg=$(jq -n --arg c "$FILE_CONN" --arg p "$dst_path" --arg f "$tgt_fmt" \
    --argjson fields "$tgt_fields" --argjson map "$tgt_map" --argjson x "$tgt_extra" \
    '{connection_id:$c, path:$p, format:$f, fields:$fields, mappings:$map} + $x')
  if [[ "$tgt_fmt" == "csv" || "$tgt_fmt" == "raw" ]]; then
    tgt_cfg=$(echo "$tgt_cfg" | jq '.separators=["comma","newline"]')
  fi

  graph=$(jq -n --argjson s "$src_cfg" --argjson t "$tgt_cfg" \
    '{nodes:[{id:"src",type:"source",config:$s},{id:"dst",type:"target",config:$t}],edges:[{source:"src",target:"dst"}]}')
  create_flow "FMT-$fmt" "Format $fmt (connecteur file)" "$graph" >/dev/null
  echo "  FMT-$fmt"
  CREATED=$((CREATED + 1))
done

# --- connecteurs (hors file déjà couvert par formats) ---
echo "=== flux connecteurs ==="

source_cfg_for() {
  local type="$1" cid="$2"
  case "$type" in
    file|ftp|sftp|s3|gcs|azure_blob)
      jq -n --arg c "$cid" --arg p "$FIX_REL/sample.csv" --argjson fields "$FIELDS" \
        '{connection_id:$c, path:$p, format:"csv", separators:["comma","newline"], fields:$fields}'
      ;;
    postgresql|mysql|sqlite|sqlserver|duckdb|oracle|snowflake|bigquery|azure_sql|redshift)
      jq -n --arg c "$cid" '{connection_id:$c, table:"demo_table", limit:100}'
      ;;
    mongodb)
      jq -n --arg c "$cid" '{connection_id:$c, database:"demo", collection:"items", limit:100}'
      ;;
    redis)
      jq -n --arg c "$cid" '{connection_id:$c, redis_operation:"keys", pattern:"*", limit:100}'
      ;;
    elasticsearch|opensearch)
      jq -n --arg c "$cid" '{connection_id:$c, index:"demo", query:"*", limit:100}'
      ;;
    http)
      jq -n --arg c "$cid" '{connection_id:$c, path:"/", items_path:"", limit:100}'
      ;;
    graphql)
      jq -n --arg c "$cid" \
        '{connection_id:$c, query:"{ __typename }", items_path:"", limit:100}'
      ;;
    kafka)
      jq -n --arg c "$cid" '{connection_id:$c, topic:"demo", max_messages:10, timeout_ms:2000}'
      ;;
    rabbitmq)
      jq -n --arg c "$cid" '{connection_id:$c, queue:"demo", max_messages:10}'
      ;;
    cassandra|neo4j|gremlin|databricks|athena)
      jq -n --arg c "$cid" '{connection_id:$c, query:"SELECT 1", limit:100}'
      ;;
    dynamodb)
      jq -n --arg c "$cid" '{connection_id:$c, table:"demo", limit:100}'
      ;;
    salesforce)
      jq -n --arg c "$cid" '{connection_id:$c, object:"Account", query:"SELECT Id, Name FROM Account", limit:100}'
      ;;
    hubspot)
      jq -n --arg c "$cid" '{connection_id:$c, object:"contacts", limit:100}'
      ;;
    slack)
      jq -n --arg c "$cid" '{connection_id:$c, channel:"C00000000", limit:50}'
      ;;
    imap)
      jq -n --arg c "$cid" '{connection_id:$c, limit:20}'
      ;;
    smtp)
      # smtp = cible seule → on met une source file
      jq -n --arg c "$FILE_CONN" --arg p "$FIX_REL/sample.csv" --argjson fields "$FIELDS" \
        '{connection_id:$c, path:$p, format:"csv", separators:["comma","newline"], fields:$fields}'
      ;;
    *)
      jq -n --arg c "$cid" '{connection_id:$c}'
      ;;
  esac
}

target_cfg_for() {
  local type="$1" cid="$2"
  local out="$OUT_REL/conn_${type}_out.csv"
  case "$type" in
    smtp)
      jq -n --arg c "$cid" --argjson fields "$FIELDS" --argjson map "$MAPPINGS" \
        '{connection_id:$c, fields:$fields, mappings:$map, to:"demo@example.com", subject:"BorderFlow catalogue", format:"csv"}'
      ;;
    file|ftp|sftp|s3|gcs|azure_blob)
      jq -n --arg c "$cid" --arg p "$out" --argjson fields "$FIELDS" --argjson map "$MAPPINGS" \
        '{connection_id:$c, path:$p, format:"csv", separators:["comma","newline"], fields:$fields, mappings:$map}'
      ;;
    postgresql|mysql|sqlite|sqlserver|duckdb|oracle|snowflake|bigquery|azure_sql|redshift)
      jq -n --arg c "$cid" --argjson fields "$FIELDS" --argjson map "$MAPPINGS" \
        '{connection_id:$c, table:"demo_table_out", fields:$fields, mappings:$map, truncate:false}'
      ;;
    mongodb)
      jq -n --arg c "$cid" --argjson fields "$FIELDS" --argjson map "$MAPPINGS" \
        '{connection_id:$c, database:"demo", collection:"items_out", fields:$fields, mappings:$map}'
      ;;
    *)
      # cible fichier locale par défaut
      jq -n --arg c "$FILE_CONN" --arg p "$out" --argjson fields "$FIELDS" --argjson map "$MAPPINGS" \
        '{connection_id:$c, path:$p, format:"csv", separators:["comma","newline"], fields:$fields, mappings:$map}'
      ;;
  esac
}

for type in file ftp sftp s3 gcs azure_blob postgresql mysql sqlite sqlserver duckdb oracle \
  snowflake bigquery mongodb redis elasticsearch opensearch http graphql kafka rabbitmq \
  cassandra neo4j dynamodb gremlin redshift databricks athena salesforce hubspot slack \
  azure_sql imap smtp; do
  cid="${CONN_IDS[$type]:-}"
  if [[ -z "$cid" ]]; then
    echo "  SKIP $type (pas de connexion)"
    continue
  fi
  scfg=$(source_cfg_for "$type" "$cid")
  tcfg=$(target_cfg_for "$type" "$cid")
  graph=$(jq -n --argjson s "$scfg" --argjson t "$tcfg" \
    '{nodes:[{id:"src",type:"source",config:$s},{id:"dst",type:"target",config:$t}],edges:[{source:"src",target:"dst"}]}')
  create_flow "CONN-$type" "Connecteur $type (stub catalogue)" "$graph" >/dev/null
  echo "  CONN-$type"
  CREATED=$((CREATED + 1))
done

# --- modules process ---
echo "=== flux modules ==="
SRC_SMALL="$FIX_REL/sample.csv"
mod_graph_base() {
  local mid="$1" mtype="$2" mcfg="$3" dst="$4"
  jq -n --arg c "$FILE_CONN" --arg src "$SRC_SMALL" --arg dst "$dst" \
    --arg mid "$mid" --arg mt "$mtype" --argjson mc "$mcfg" --argjson fields "$FIELDS" --argjson map "$MAPPINGS" '
  {
    nodes:[
      {id:"s",type:"source",config:{connection_id:$c,path:$src,format:"csv",separators:["comma","newline"],fields:$fields}},
      {id:$mid,type:$mt,config:$mc},
      {id:"y",type:"target",config:{connection_id:$c,path:$dst,format:"csv",separators:["comma","newline"],fields:$fields,mappings:$map}}
    ],
    edges:[{source:"s",target:$mid},{source:$mid,target:"y"}]
  }'
}

G=$(mod_graph_base f filter '{"expression":"actif == \"true\""}' "$OUT_REL/mod_filter.csv")
create_flow "MOD-filter" "Module filtre" "$G" >/dev/null; CREATED=$((CREATED+1))
G=$(mod_graph_base t transform '{"variables":[{"name":"pays_up","expression":"upper(pays)"}]}' "$OUT_REL/mod_transform.csv")
# remap fields for transform output
G=$(echo "$G" | jq --argjson f '[{"name":"id"},{"name":"nom"},{"name":"email"},{"name":"ville"},{"name":"pays"},{"name":"actif"},{"name":"pays_up"}]' \
  --argjson m '[{"source":"id","target":"id"},{"source":"nom","target":"nom"},{"source":"email","target":"email"},{"source":"ville","target":"ville"},{"source":"pays","target":"pays"},{"source":"actif","target":"actif"},{"source":"pays_up","target":"pays_up"}]' \
  '.nodes |= map(if .id=="y" then .config.fields=$f | .config.mappings=$m else . end)')
create_flow "MOD-transform" "Module transforme" "$G" >/dev/null; CREATED=$((CREATED+1))
G=$(mod_graph_base p sort '{"keys":[{"field":"nom","dir":"asc"}]}' "$OUT_REL/mod_sort.csv")
create_flow "MOD-sort" "Module tri" "$G" >/dev/null; CREATED=$((CREATED+1))
G=$(mod_graph_base p deduplicate '{"keys":["email"]}' "$OUT_REL/mod_dedupe.csv")
create_flow "MOD-deduplicate" "Module dédup" "$G" >/dev/null; CREATED=$((CREATED+1))
G=$(mod_graph_base p aggregate '{"group_by":["pays"],"metrics":[{"fn":"count","field":"","as":"n"}]}' "$OUT_REL/mod_agg.csv")
G=$(echo "$G" | jq --argjson f '[{"name":"pays"},{"name":"n"}]' \
  --argjson m '[{"source":"pays","target":"pays"},{"source":"n","target":"n"}]' \
  '.nodes |= map(if .id=="y" then .config.fields=$f | .config.mappings=$m else . end)')
create_flow "MOD-aggregate" "Module agrégat" "$G" >/dev/null; CREATED=$((CREATED+1))

# if_else
G=$(jq -n --arg c "$FILE_CONN" --arg src "$SRC_SMALL" --argjson fields "$FIELDS" --argjson map "$MAPPINGS" \
  --arg t1 "$OUT_REL/mod_if_true.csv" --arg t2 "$OUT_REL/mod_if_false.csv" '
{nodes:[
  {id:"s",type:"source",config:{connection_id:$c,path:$src,format:"csv",separators:["comma","newline"],fields:$fields}},
  {id:"i",type:"if_else",config:{expression:"actif == \"true\""}},
  {id:"y1",type:"target",config:{connection_id:$c,path:$t1,format:"csv",separators:["comma","newline"],fields:$fields,mappings:$map}},
  {id:"y2",type:"target",config:{connection_id:$c,path:$t2,format:"csv",separators:["comma","newline"],fields:$fields,mappings:$map}}
],edges:[
  {source:"s",target:"i"},
  {source:"i",source_port:"true",target:"y1"},
  {source:"i",source_port:"false",target:"y2"}
]}')
create_flow "MOD-if_else" "Module si/sinon" "$G" >/dev/null; CREATED=$((CREATED+1))

# switch
G=$(jq -n --arg c "$FILE_CONN" --arg src "$SRC_SMALL" --argjson fields "$FIELDS" --argjson map "$MAPPINGS" \
  --arg t1 "$OUT_REL/mod_sw_fr.csv" --arg t2 "$OUT_REL/mod_sw_default.csv" '
{nodes:[
  {id:"s",type:"source",config:{connection_id:$c,path:$src,format:"csv",separators:["comma","newline"],fields:$fields}},
  {id:"w",type:"switch",config:{field:"pays",cases:[{value:"FR"}]}},
  {id:"y1",type:"target",config:{connection_id:$c,path:$t1,format:"csv",separators:["comma","newline"],fields:$fields,mappings:$map}},
  {id:"y2",type:"target",config:{connection_id:$c,path:$t2,format:"csv",separators:["comma","newline"],fields:$fields,mappings:$map}}
],edges:[
  {source:"s",target:"w"},
  {source:"w",source_port:"case_0",target:"y1"},
  {source:"w",source_port:"default",target:"y2"}
]}')
create_flow "MOD-switch" "Module switch" "$G" >/dev/null; CREATED=$((CREATED+1))

# join
G=$(jq -n --arg c "$FILE_CONN" --arg src "$SRC_SMALL" --arg dst "$OUT_REL/mod_join.csv" '
{nodes:[
  {id:"a",type:"source",config:{connection_id:$c,path:$src,format:"csv",separators:["comma","newline"],fields:[{name:"id"},{name:"nom"}]}},
  {id:"b",type:"source",config:{connection_id:$c,path:$src,format:"csv",separators:["comma","newline"],fields:[{name:"id"},{name:"ville"}]}},
  {id:"j",type:"join",config:{join_type:"inner",left_key:"id",right_key:"id",prefix_right:true}},
  {id:"y",type:"target",config:{connection_id:$c,path:$dst,format:"csv",separators:["comma","newline"],
    fields:[{name:"id"},{name:"nom"},{name:"r_ville"}],
    mappings:[{source:"id",target:"id"},{source:"nom",target:"nom"},{source:"r_ville",target:"r_ville"}]}}
],edges:[
  {source:"a",target:"j",target_port:"left"},
  {source:"b",target:"j",target_port:"right"},
  {source:"j",target:"y"}
]}')
create_flow "MOD-join" "Module jointure" "$G" >/dev/null; CREATED=$((CREATED+1))

# script
G=$(mod_graph_base p script '{"language":"javascript","mode":"row","code":"row.pays = String(row.pays||\"\").toUpperCase(); return row;"}' \
  "$OUT_REL/mod_script.csv")
create_flow "MOD-script" "Module script JS" "$G" >/dev/null; CREATED=$((CREATED+1))

echo
echo "OK — $CREATED flux dans « $FOLDER_NAME » (folder_id=$FOLDER_ID)"
echo "Ouvre le projet Intégrations → dossier « $FOLDER_NAME » dans le studio."
