#!/usr/bin/env bash
# Génère une CA + certificats serveur/client pour mTLS API↔engine (dev local).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DIR="${ENGINE_CERT_DIR:-$ROOT/deploy/certs}"
mkdir -p "$DIR"
cd "$DIR"

if [[ -f ca.crt && -f server.crt && -f client.crt && "${FORCE:-0}" != "1" ]]; then
  echo "Certs déjà présents dans $DIR (FORCE=1 pour régénérer)"
  exit 0
fi

openssl version >/dev/null

# CA
openssl req -x509 -newkey rsa:2048 -nodes -days 3650 \
  -keyout ca.key -out ca.crt \
  -subj "/CN=BorderFlow Dev CA" 2>/dev/null

# Server (engine) — SAN localhost + 127.0.0.1
openssl req -newkey rsa:2048 -nodes -keyout server.key -out server.csr \
  -subj "/CN=localhost" 2>/dev/null
cat > server.ext <<'EOF'
subjectAltName=DNS:localhost,IP:127.0.0.1
extendedKeyUsage=serverAuth
EOF
openssl x509 -req -in server.csr -CA ca.crt -CAkey ca.key -CAcreateserial \
  -out server.crt -days 825 -extfile server.ext 2>/dev/null

# Client (API)
openssl req -newkey rsa:2048 -nodes -keyout client.key -out client.csr \
  -subj "/CN=borderflow-api" 2>/dev/null
cat > client.ext <<'EOF'
extendedKeyUsage=clientAuth
EOF
openssl x509 -req -in client.csr -CA ca.crt -CAkey ca.key -CAcreateserial \
  -out client.crt -days 825 -extfile client.ext 2>/dev/null

rm -f server.csr client.csr server.ext client.ext ca.srl
chmod 600 ca.key server.key client.key

cat <<EOF
OK — certs dans $DIR

Engine :
  export ENGINE_TLS_CERT=$DIR/server.crt
  export ENGINE_TLS_KEY=$DIR/server.key
  export ENGINE_TLS_CA=$DIR/ca.crt

API :
  export ENGINE_GRPC_URL=https://127.0.0.1:50051
  export ENGINE_TLS_CA=$DIR/ca.crt
  export ENGINE_TLS_CLIENT_CERT=$DIR/client.crt
  export ENGINE_TLS_CLIENT_KEY=$DIR/client.key
  export ENGINE_TLS_DOMAIN=localhost
EOF
