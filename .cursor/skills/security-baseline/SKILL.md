---
name: security-baseline
description: >-
  Baseline sécurité BorderFlow (FT-09) : secrets, auth/RBAC, SSRF/egress,
  sandbox WASM, credentials, headers/CORS. Use before implementing or reviewing
  auth, JWT, encryption, connections/secrets, HTTP connectors, webhooks,
  templates env.*, WASM sandbox, tenancy/RBAC, deploy/TLS, or any FT-09 work.
---

# Security baseline — BorderFlow

Lire ce skill **avant** tout code ou revue touchant la surface sécu.

Source de vérité : `docs/fiches/09-security-baseline.md` (FT-09).  
Mémoire v2 : `archive/analyse/01-securite.md`, `05-securite-approfondie.md`  
(via skill `archive-mine` — ne pas reporter le code archive).

Ce skill **n’est pas** un audit adversariel : pour une revue de diff explicite,
utiliser le skill Cursor `review-security`.

---

## Quand l’appliquer

Auth, JWT, refresh, passwords · chiffrement credentials · connecteurs HTTP/BDD
· webhooks · templates `env.*` · sandbox WASM / WASI · RBAC / multi-tenant ·
CORS / headers proxy · rate limit · settings sensibles · compose / secrets boot.

Si hors périmètre (pure UI visuelle, doc produit) → skip.

---

## Parcours

1. Lire FT-09 (contrôles + critères d’acceptation).
2. Si le domaine a une histoire v2 → miner archive sécu (`archive-mine`).
3. Implémenter / revoir en appliquant la checklist ci-dessous.
4. Couvrir au minimum ce qui est touché : auth/RBAC isolation, deny SSRF basique,
   fail-fast secrets manquants.

---

## Checklist non-négociable (prod)

Reprendre FT-09 ; ne pas inventer de politique parallèle.

- [ ] Pas de JWT / `ENCRYPTION_KEY` par défaut — fail-fast au boot
- [ ] Argon2 passwords ; refresh hashés + rotation
- [ ] Credentials AES-GCM ; jamais renvoyés par l’API
- [ ] SSRF : deny loopback / link-local / RFC1918 (paramétrable) sur HTTP & tests
- [ ] TLS sortant par défaut ; `trust_cert` / NoTls = opt-in explicite UI
- [ ] Allowlist `env.*` pour templates
- [ ] Rate limit : login, register, refresh, webhooks, run public
- [ ] SQL paramétré ; identifiants validés côté moteur
- [ ] Sandbox WASM : fuel + mémoire + WASI minimal ; fichiers anti-`..`
- [ ] RBAC + 404 cross-tenant ; pas d’escalade ACL template → credentials
- [ ] Settings sensibles (SMTP…) réservés admin
- [ ] Conteneurs non-root ; pas de volume data naïf multi-tenant
- [ ] Headers sécu (HSTS, CSP, X-Frame-Options…) dès TLS ; CORS origine explicite hors dev
- [ ] gRPC engine authentifié (mTLS ou shared secret)

Préserver aussi : anti-énumération login ; OAuth state + PKCE quand OAuth arrive.

---

## Interdits (ne pas réintroduire)

- Secret JWT ou clé de chiffrement hardcodée / valeur « dev-only »
- Credentials ou secrets SMTP exposés hors rôle admin
- Egress interne non filtré (SSRF) sur connecteurs ou notifications
- `{{env.*}}` sans allowlist
- Sandbox WASM permissive (WASI large, pas de fuel/mémoire)
- Fuite cross-tenant / IDOR (préférer 404)
- Conteneurs root ou data partagée entre tenants « pour simplifier »

---

## Décisions ouvertes (ne pas figer ici)

- Politique exacte `ALLOW_PRIVATE_EGRESS` (self-host LAN) → FT-09
- CSP stricte vs éditeur code (CodeMirror) → FT-09

En cas de doute : noter dans la slice / fiche, ne pas inventer une règle silencieuse.
