# FT-09 — Baseline sécurité

- Statut: ready
- Owner: Architecte
- Liens archive: `archive/analyse/01-securite.md`, `05-securite-approfondie.md`

## Objectif

Non-négociables de sécurité pour le rebuild : ne pas reproduire les failles
critiques/élevées de la v2.

## Périmètre / Non-objectifs

**In** : contrôles obligatoires listés ci-dessous.
**Out** : audit formel tiers, certifications.

## Concepts & modèle de données

N/A — contraintes transverses.

## Contrats (API REST / gRPC / events UI)

- Headers sécu via reverse proxy (HSTS, CSP, X-Frame-Options, …) dès TLS
- gRPC engine authentifié : shared secret (`x-engine-token`) **et** mTLS
  optionnel (`ENGINE_TLS_*`, `./deploy/gen_engine_mtls.sh`)
- CORS : origine explicite requise hors dev

## Règles métier & sécurité

### Doit être vrai dès la première prod

1. **Pas de secret JWT / ENCRYPTION_KEY par défaut** — fail-fast au boot
2. **Argon2** passwords ; refresh **hashés + rotation** ; idéalement détection reuse
3. **AES-GCM** credentials ; jamais renvoyés par l’API
4. **SSRF** : blocage loopback / link-local / RFC1918 (paramétrable) sur HTTP & tests
5. **TLS** vers cibles externes par défaut ; trust_cert / NoTls opt-in UI
6. **Allowlist `env.*`** pour templates
7. **Rate limit** login, register, refresh, webhooks, run public
8. **SQL** paramétré ; identifiants validés côté moteur
9. **Sandbox** WASM fuel + mémoire + WASI minimal
10. **RBAC** + 404 cross-tenant ; pas d’escalade ACL template→credentials
11. **Settings sensibles** (SMTP…) réservés admin
12. Conteneurs **non-root** ; pas de volume data partagé naïf multi-tenant

### Préserver de la v2

- Anti-énumération login
- OAuth state + PKCE (quand OAuth arrivera)
- Sandbox fichiers anti-`..`

## Critères d’acceptation

- [ ] Checklist ci-dessus reprise dans les revues de slice
- [x] Tests automatisés pour auth, RBAC isolation, SSRF deny basique
  (`ft09_checks` unit + `tests/ft09_smoke.sh` 404/egress ; campagne Viewer RBAC)
- [x] Compose / doc : variables obligatoires documentées (FT-10)

## Décisions ouvertes

- Politique exacte `ALLOW_PRIVATE_EGRESS` pour self-host LAN
- CSP stricte compatible éditeur code (CodeMirror)

## Références archive

- `archive/analyse/01-securite.md`, `05-securite-approfondie.md`
- Synthèse priorités dans `archive/analyse/README.md`
