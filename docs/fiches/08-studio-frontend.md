# FT-08 — Studio frontend (web)

- Statut: ready
- Owner: Frontend
- Liens archive: spec §20 ; ux-analyse* ; retour_test_*

## Objectif

Interface web SvelteKit : studio d’édition, ops, admin — claire, lisible,
sans Tauri.

## Périmètre / Non-objectifs

**In**

- Routes : login/onboarding, studio, ops, admin, profil
- Canvas node-based (libellé techno à figer : Rete.js ou alternative)
- Bibliothèque nœuds, grille ; édition module = bandeaux bas + popup agrandie ([FT-12](12-module-editor-shell.md))
- Panneau droite : contexte **flux** (infos, logs, erreurs) — pas la config nœud
- Historique exécutions **du flux** dans le rail Logs → [FT-13](13-historique-flux-studio.md)
- Ops : historique **global** → [FT-14](14-ops-historique-global.md) (API [FT-07](07-execution-ops.md))
- Dirty / brouillon, publish, undo, multi-select, copy-paste nœuds
- i18n FR/EN de base
- Header shell : marque / env / UserMenu ; intentions via rail ([FT-23](23-app-shell-onglets-flux.md))

**Out**

- Shell Tauri / deep links desktop
- Densité « dashboard marketing » ; viser clarté opérationnelle

## Concepts & modèle de données

- Stores : auth (mémoire), context org/ws, theme, toasts
- Onglets flux ouverts + drafts mémoire : [FT-23](23-app-shell-onglets-flux.md)
- Catalogue nœuds aligné FT-06

## Contrats (API REST / gRPC / events UI)

- Client HTTP unique (`lib/api`) typé
- Gestion 401 → refresh → relogin
- `beforeNavigate` : confirm si dirty (ou auto-draft selon prefs)

## Règles métier & sécurité

- Pas de secrets dans localStorage
- Tokens : préférer mémoire (+ refresh sécurisé)
- Confirmation suppressions destructives
- Accessibilité de base (focus, contrastes, tailles de police lisibles)

## Critères d’acceptation

- [x] Parcours register → onboarding → studio
- [x] Créer projet/template, éditer graphe, sauvegarder, publier
- [ ] Panneaux redimensionnables ; config nœud selon FT-06
- [x] Ops : exécutions en première vue ([FT-14](14-ops-historique-global.md))
- [x] Studio : historique du flux dans le rail Logs ([FT-13](13-historique-flux-studio.md))
- [x] Aucune dépendance Tauri dans le package

## Décisions ouvertes

- Garder Rete.js v2 ou autre éditeur
- Design system / CSS (Tailwind ou autre) — à choisir au scaffold

## Références archive

- `archive/integrateur-frontend/`
- `archive/ux-analyse.md`, `ux-analyse-2.md`
- `archive/analyse/14-ux-disposition.md`
- `archive/retour_test_01.md` … `06.md`
