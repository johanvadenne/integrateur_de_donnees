# FT-17 — Petites dettes produit (studio)

- Statut: ready
- Owner: Frontend
- Liens : [FT-08](08-studio-frontend.md), [FT-11](11-modules-edition.md),
  [FT-12](12-module-editor-shell.md), [FT-23](23-app-shell-onglets-flux.md),
  [FT-24](24-backlog-prochaines-slices.md), skill `ux-frontend`
- Hors scope : nouvelles features modules / Connexion FT-06 / Engine FT-05

## Objectif

Fermer les **petites dettes** du studio qui polluent la qualité perçue et le
code, sans ouvrir une nouvelle feature produit : nettoyer le **legacy** de
l’ancienne popup, et s’assurer que **dirty** (modèle FT-23) + **refus de
câblage** sont corrects et sans code mort.

## Périmètre / Non-objectifs

**In**

1. **Legacy popup** — retirer tout reste de l’ancienne `node-popup` flottante
   après FT-12 (`ModuleEditorShell`) :
   - état / handlers morts : `popupMaximized`, `popupDragging`,
     `startPopupDrag`, `startPopupResize`, `togglePopupMaximize`, etc.
   - CSS orphelin `.node-popup*` dans `flows/[id]/+page.svelte`
   - types / branches d’onglets `'test'` morts si encore présents côté page
     (Test = bandeau 2 FT-12)
2. **Dirty (aligné FT-23)** :
   - navigation in-app (`beforeNavigate`) : **stash** du graphe si l’onglet
     reste ouvert — **pas** de confirm systématique
   - fermeture d’un onglet dirty (`OpenFlowTabs`) : **confirm**
   - refresh / fermeture onglet navigateur : **`beforeunload`** si dirty
   - graphe / méta propres → aucune garde
3. **Refus de câblage** — feedback visible (toast / flash canvas) quand une
   arête est refusée (ex. depuis cible, vers source, ports incompatibles) ;
   message court, auto-dismiss ; pas de paragraphe d’aide
4. Vérifier qu’il n’y a **qu’une maison** pour éditer un module (shell FT-12)

**Out**

- Refonte shell FT-12
- Nouveaux modules / runner
- Campagne FT-15 / FT-16
- i18n complète ; redesign tokens

## Concepts & modèle de données

Pas de nouveau modèle métier.

| Dette | Symptôme | Cible |
|-------|----------|--------|
| Legacy | Handlers/CSS `node-popup` encore dans la page | Zéro référence |
| Dirty | Confirm navigation in-app (obsolète FT-23) ou perte sans garde | Stash in-app ; confirm close-tab + `beforeunload` |
| Câblage | Lien impossible sans feedback | `wireFlash` (ou toast) ≤ ~3 s |

Fichier pivot : `frontend/src/routes/flows/[id]/+page.svelte`  
Shell : `frontend/src/lib/editor/shell/*`  
Onglets : `frontend/src/lib/components/OpenFlowTabs.svelte`  
Câblage : `frontend/src/lib/editor/rete.ts` (pipe `connectioncreate`) +
callback flash page.

## Contrats (API REST / gRPC / events UI)

Aucun changement API.

Events UI locaux :

- `beforeNavigate` : stash draft si onglet encore ouvert (FT-23)
- `beforeunload` si `dirty === true`
- confirm à la fermeture d’onglet dirty (`OpenFlowTabs`)
- `showWireFlash(message)` sur refus de connexion canvas

## Règles métier & sécurité

- Confirm seulement si perte de travail réelle (fermeture onglet dirty /
  leave navigateur) — **pas** au basculement d’onglet / retour Studio
- Messages câblage : libellé métier court (1 ligne), pas de jargon Rete
- Pas de secrets dans logs flash
- a11y : `role="status"` sur le flash ; focus non piégé

## Critères d’acceptation

- [x] Aucune occurrence utile de `node-popup` / `popupMaximized` /
      `startPopupDrag` / `startPopupResize` / `togglePopupMaximize` dans le
      frontend actif (hors archive)
- [x] CSS `.node-popup` absent de la page flux
- [x] Navigation in-app dirty → stash, **sans** confirm ; brouillon
      récupérable via l’onglet
- [x] Fermeture onglet dirty → confirm ; Annuler garde l’onglet
- [x] `dirty` → refresh / fermeture onglet navigateur → dialogue navigateur
- [x] `!dirty` → navigation / fermeture onglet sans confirm
- [x] Refus de câblage → message visible sur le canvas (ou toast), disparaît seul
- [x] Édition module uniquement via FT-12 (pas de seconde UI popup)
- [x] Smoke code-path : stash `beforeNavigate`, confirm `OpenFlowTabs`,
      `beforeunload`, `wireFlash` + rejet `rete` branchés

## État livré

- Legacy popup purgé de `flows/[id]/+page.svelte`
- Dirty aligné FT-23 ; câblage via `showWireFlash`

## Décisions ouvertes

- Toast global partagé vs flash canvas local (v0 : flash canvas OK)
- Extraire helpers câblage hors `+page.svelte` (nice-to-have → FT-24 P4)

## Références

- Archive : double domicile config (`analyse/14-ux-disposition.md`) — **éviter**
- FT-12 : shell = seule maison d’édition
- FT-23 : stash in-app ; confirm = close-tab dirty + `beforeunload`
- **Garder** : feedback immédiat (Doherty) ; zéro prose
