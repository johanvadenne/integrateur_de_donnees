# Audit — review-security (Cursor Security Review)

- Date : 2026-11-12
- Scope : rebuild `api/` `engine/` `frontend/` `deploy/` vs FT-09
- Agent : security-review (branch changes)

## Verdict

v0 a des briques solides (Argon2, AES-GCM credentials, WASM fuel/mémoire,
SFTP host-key) mais **échoue plusieurs non-négociables FT-09 prod**.

## Findings P0 / High

1. **Secrets par défaut sans fail-fast** — `JWT_SECRET`, `ENCRYPTION_KEY`,
   `ENGINE_AUTH_TOKEN` (api/main.rs, crypto.rs, engine/main.rs, compose,
   Dockerfile).
2. **Surface gRPC engine** — health non authentifié ; token dév connu ;
   bind `0.0.0.0:50051` en Docker.
3. **SSRF / egress** — FTP/SFTP host arbitraire sans deny loopback/RFC1918.
4. **browse_host / pick_host_dir** — membre env peut énumérer FS sous browse root.
5. **Connections hors resource_grants** — tout membre voit/teste toutes les
   connexions de l’env.
6. **Cross-tenant 401 vs 404** — FT-09 préfère 404.
7. **Pas de rate limit** auth.
8. **Register ouvert** + seed demo passwords loggés.

## Pass / partiel

- Credentials AES-GCM non renvoyés
- SQL paramétré (sqlx)
- WASM sandbox (fuel, memory, WASI stdio)
- FTP plaintext opt-in ; SFTP fail-closed host key

## Priorités

| P | Action |
|---|--------|
| P0 | Fail-fast secrets + retirer defaults images/compose |
| P0 | Engine : token fort, bind loopback, health restreint |
| P0 | Egress filter FTP/SFTP (+ futur HTTP) |
| P1 | RBAC connexions ; 404 cross-tenant ; rate limit auth |
| P1 | Gate register / browse_host en prod |
| P2 | CORS_ALLOWED_ORIGIN ; headers proxy ; refresh reuse detection |
| P2 | Tests auto auth/RBAC/SSRF (critère FT-09) |
