# FT-23 — Shell app : rail + onglets flux

- Statut: ready
- Owner: Frontend
- Liens : [FT-08](08-studio-frontend.md), [FT-12](12-module-editor-shell.md)

## Objectif

Unifier la navigation produit (Studio / Ops / Paramètres) dans un **rail
gauche** et permettre d’**ouvrir plusieurs flux** via une barre d’onglets
toujours visible — revenir au mapping sans perdre le brouillon en mémoire.

## Périmètre / Non-objectifs

**In**

- Rail intentions : Construire `/`, Superviser `/ops/executions`, Régler
  `/settings` (icônes + `title` / `aria-label`)
- Barre d’onglets flux ouverts (meta en `sessionStorage`)
- Draft graphe en mémoire **et** `sessionStorage` (survit au F5 de l’onglet)
- Shell partagé via layout ; login / onboarding hors chrome
- Indicateur dirty + `ConfirmDialog` à la **fermeture** d’un onglet dirty

**Out**

- Plusieurs canvas Rete montés en parallèle
- Persist drafts chiffrés longue durée (`localStorage` / serveur)
- Collab / partage d’onglets
- 4e item rail « Environnements » (reste UserMenu / onboarding)

## Concepts & modèle de données

### Store `openFlows`

```ts
type OpenFlowTab = { id: string; name: string; dirty: boolean };
// drafts: Map + sessionStorage key borderflow.open-flow-drafts
```

API : `open`, `activate`, `close`, `setDirty`, `rename`, `stashDraft`,
`takeDraft`.

### Shell

- `AppShell` : rail + header (marque, env, UserMenu) + `OpenFlowTabs` + body
- Rail app ≠ `modules-rail` (palette FT-12) ≠ rail droit outils

### Éditeur

Une instance Rete sur `/flows/[id]` : stash avant navigation, restore via
`takeDraft` sinon `loadFlow` API ; réaction sur `$page.params.id`.

## Contrats (API REST / gRPC / events UI)

- Aucun nouvel endpoint
- Ouverture flux : `openFlows.open` puis `goto(/flows/{id})`
- Dirty close : `ConfirmDialog` avant `close` + drop draft

## Règles métier & sécurité

- Graphe brouillon en `sessionStorage` (onglet navigateur) ; pas de `localStorage` permanente
- `beforeunload` si dirty actif
- Navigation in-app : stash, pas de confirm systématique (le travail reste
  accessible via l’onglet)

## Critères d'acceptation

- [x] Rail unique cohérent sur Studio, éditeur, Ops, Paramètres
- [x] Login / onboarding sans rail ni onglets
- [x] Ouvrir 2+ flux → 2+ onglets ; quitter l’éditeur → onglets restent
- [x] Reclic onglet → mapping restauré (draft si dirty)
- [x] Fermeture onglet dirty → confirm ; sinon fermeture immédiate
- [x] Plus de boutons Studio / Ops / Paramètres dupliqués dans les headers page

## État livré (v0)

- `AppShell` + rail + `OpenFlowTabs` via `+layout.svelte`
- Store `openFlows` (meta + drafts `sessionStorage`)
- Éditeur : stash `beforeNavigate`, restore draft, reload sur `params.id`

## Décisions ouvertes

- Aucune pour v0 (1A + 2A figés)

## Références archive

- FT-08 stores `tabs/drafts` (concept)
- Patterns IDE / n8n (rail + document tabs)
