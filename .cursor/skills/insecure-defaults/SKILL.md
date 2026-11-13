---
name: insecure-defaults
description: >-
  Audit insecure default configuration: fallback secrets, default credentials,
  fail-open switches, weak crypto, permissive access, debug leakage. Adapted
  from Trail of Bits insecure-defaults for Cursor. Use during security audits
  or when reviewing auth/secrets/deploy boot.
---

# Insecure defaults (Cursor adaptation)

Corpus : `references/*.md` dans ce dossier (ToB). **Lire le corpus avant de
conclure** — ne pas inventer de catégories.

## Catégories

1. Fallback secrets (`fallback-secrets.md`)
2. Default credentials (`default-credentials.md`)
3. Fail-open security (`fail-open-security.md`)
4. Weak crypto (`weak-crypto.md`)
5. Permissive access (`permissive-access.md`)
6. Debug leakage (`debug-features.md`)

## Parcours BorderFlow

1. Lire chaque `references/<id>.md` (Report when / Skip when).
2. Sweep `api/`, `engine/`, `frontend/`, `deploy/` (hors `archive/`,
   `_vendor`, `node_modules`, `target`).
3. Pour chaque candidat : tracer jusqu’à la décision sécu ; réfuter si le
   chemin n’est jamais atteint en prod **et** fail-closed.
4. Croiser avec skill projet `security-baseline` / FT-09 (JWT,
   `ENCRYPTION_KEY`, CORS, SSRF).

## Sortie

Table : Severity | Category | Location | Finding | Refuted? | Fix 1-ligne.
