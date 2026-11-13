# FT-01 — Authentification & RBAC

- Statut: ready
- Owner: Backend
- Liens archive: spec §5–6, `archive/analyse/01-securite.md`, `05-securite-approfondie.md`

## Objectif

Permettre inscription / connexion sécurisées et un contrôle d’accès cohérent
org + workspace.

## Périmètre / Non-objectifs

**In (v0)**

- Email + mot de passe (Argon2)
- Access JWT court + refresh opaque rotatif stocké haché
- Logout / révocation session
- Rôles org : Owner, Admin, Member
- Rôles workspace : Admin, Editor, Viewer
- Règle du dernier admin org (non rétrogradable / non supprimable)

**Out (v0)**

- OAuth Google/GitHub/Microsoft (prévu plus tard)
- Permissions granulaires par template (post-MVP)

## Concepts & modèle de données

- `users`, `sessions` / `refresh_tokens`, `org_members`, `workspace_members`
- Access token : claims user id + durée ~15 min
- Refresh : ~7 jours, hash SHA-256 en base, rotation à chaque usage

## Contrats (API REST / gRPC / events UI)

```
POST /api/auth/register
POST /api/auth/login
POST /api/auth/refresh
POST /api/auth/logout
GET  /api/users/me
PUT  /api/users/me
PUT  /api/users/me/password
GET  /api/users/me/sessions
DELETE /api/users/me/sessions/:id
```

RBAC : middleware / extractors ; ressource inaccessible à un non-membre → **404**
(pas 403) pour limiter l’énumération.

## Règles métier & sécurité

- Politique mot de passe forte + confirmation à l’inscription (retour UX)
- Message login anti-énumération (identique succès/échec compte)
- Pas de secret JWT par défaut en production (refus de démarrer)
- Rate limit login/register/refresh (FT-09)
- Refresh token : détection de réutilisation souhaitée (invalidate famille)

## Critères d’acceptation

- [x] Register + login + refresh + logout fonctionnels
- [x] Mot de passe Argon2 ; refresh hashé + rotation
- [ ] Impossible de retirer le dernier admin d’une org
- [x] Accès cross-org/workspace → 404
- [ ] Tests : flux auth + cas RBAC de base

## Décisions ouvertes

- Stockage access token côté front : mémoire vs cookie httpOnly (éviter localStorage)
- OAuth : priorité post-v0

## Références archive

- `archive/integrateur-api/src/auth/`
- `archive/analyse/01-securite.md` (points positifs + S5/S7)
- `archive/analyse/05-securite-approfondie.md` SA1–SA4
- `archive/retour_test_02.md` (jauge mdp, double saisie, dernier admin)
