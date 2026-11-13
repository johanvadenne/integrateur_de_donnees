# Audit — verify-local

- Date : 2026-11-13 (re-run post P0–P2 + a11y/FT-09 smoke)
- Scope : preuves locales après fixes audit

## verify-local

- Health API : **OK** (`GET /health`)
- Docker compose `db` : **OK** (`postgres:17-alpine`, port 5432)
- Engine gRPC : **OK** (`127.0.0.1:50051`)
- `cargo test -p borderflow-api` : **OK** (21 passed dont 5 `ft09_checks`)
- `cargo test -p borderflow-engine` : **OK** (9 passed — session antérieure)
- `./tests/ft09_smoke.sh` : **OK** (404 cross-id + egress FTP loopback)
- Campagne `./tests/campaign/run_ft15.sh` : **OK** (`CAMPAGNE OK`, incl. csv→jsonl, Viewer RBAC, volume 10k)
- Smoke API : **OK** (via campagne + ft09)
- Smoke UI : **OK** (campagne)

## Notes

Docker : utiliser le groupe `docker` si besoin (`sg docker -c 'docker compose …'`).
Local secrets : `ALLOW_INSECURE_DEFAULTS=true` + `deploy/.env`.
