# FT-02 — Environnements & hiérarchie

- Statut: ready
- Owner: Backend + Frontend
- Liens archive: spec §4 (héritage), retours admin / suppression

## Objectif

Structurer le contenu d’un **environnement** et contrôler lecture / modification
via une page de paramètres, avec au moins un admin aux droits absolus.

## Périmètre / Non-objectifs

**In**

- Environnement sélectionnable à l’onboarding
- Hiérarchie : Environnement → **Branche** → **Projet** → **Dossier**
- Membres d’environnement ; rôle `admin` | `member`
- Admin : droits absolus (lecture + écriture partout)
- Membres : droits `read` / `write` par ressource (branche, projet, dossier),
  définis dans **Paramètres**
- Au moins un admin par environnement (non rétrogradable / non retirable)

**Out**

- Pipelines / studio avancé (slices FT-04 suivantes)
- Branding avancé, invitations email asynchrones

## Concepts & modèle de données

```
Environnement
└── Branche
      └── Projet
            └── Dossier
```

- L’environnement est le contexte courant après onboarding.
- Les flux vivent **dans** un dossier (voir FT-04).
- Projet / dossier : `name`, `description` (optionnelle), `created_at`, `created_by`.
- Source de vérité : **PostgreSQL** (sqlx + migrations `api/migrations/`).

## Contrats (API REST)

```
GET/POST  /api/environments
GET       /api/environments/:id/tree
POST      /api/environments/:id/branches
POST      /api/branches/:id/projects
POST      /api/projects/:id/folders

GET/POST  /api/environments/:id/members
PUT/DELETE /api/environments/:id/members/:userId

GET/PUT   /api/environments/:id/permissions
```

## Règles métier & sécurité

- Isolation stricte entre environnements (404 si hors membre)
- `admin` ignore les ACL ressources
- `member` : accès uniquement aux ressources avec grant `read` / `write`
- Write implique read
- Impossible de retirer ou rétrograder le **dernier** admin
- Créateur d’environnement = admin initial

## Critères d’acceptation

- [x] Après création d’environnement : arbre vide ou seed, admin = créateur
- [x] Créer branche → projet → dossier (admin ou write sur parent)
- [x] Page Paramètres : membres + droits read/write
- [x] Dernier admin protégé
- [x] Member sans grant ne voit pas la ressource dans l’arbre

## Décisions ouvertes

- Héritage automatique des droits parent → enfant (v0 : grants explicites)
- Invitation par email vs ajout d’utilisateur déjà inscrit

## Références archive

- `archive/spec-integrateur-v2.md` §4, §6
- `archive/retour_test_02.md` (dernier admin)
