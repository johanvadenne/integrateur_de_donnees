# FT-12 — Shell d’édition de module (studio)

- Statut: done
- Owner: Frontend
- Liens archive: ux-analyse* ; analyse/14-ux-disposition ; retour_test_05/06 ; skill ux-frontend
- Complète : [08-studio-frontend.md](08-studio-frontend.md), [11-modules-edition.md](11-modules-edition.md)
- Passe UX panneaux / aperçu / canvas : [FT-18](18-studio-module-ux-pass.md)
- Dépend de : FT-11 (panneaux config, `POST .../nodes/:nodeId/test`, design-issues)

## Objectif

Définir **où** et **comment** le développeur édite un module, sans mélanger avec
les outils du **flux entier**.

Contrainte produit (décidée) :

| Zone | Rôle | Ne contient pas |
|------|------|-----------------|
| **Rail droit** | Flux : infos, logs + historique exécutions du flux ([FT-13](13-historique-flux-studio.md)), erreurs de conception | Config d’un nœud |
| **Bandeaux bas** | Édition + aperçu / test du **module** sélectionné | Logs / historique d’exécution flux |
| **Mode Agrandir** | Même UI, surface ~70–90 % du stage, redimensionnable | Deuxième formulaire divergent |

Inspirations comportementales (pas copie visuelle) : n8n (params + test liés au
nœud) ; Informatica (surface large pour mapping) ; BorderFlow (zéro prose,
onglets 1–2 mots, canvas dominant quand bandeaux repliés).

## Périmètre / Non-objectifs

**In**

- Remplacer la popup flottante actuelle (`node-popup` dans
  `frontend/src/routes/flows/[id]/+page.svelte`) par le shell **dock bas** + mode
  **agrandi**
- Bandeau 1 **Édition** + bandeau 2 **Aperçu / Test** (module)
- Hauteurs redimensionnables + repli ; largeur = pleine zone canvas (hors palette
  et rail)
- Mode **Agrandir** : overlay / dialog redimensionnable, **mêmes** composants /
  état formulaire
- Empty state si aucun nœud sélectionné (une ligne max)
- Persistance locale des hauteurs / replis / `expandedRect` (sessionStorage)
- Brancher panneaux existants : source / cible / `ProcessPanel` (FT-11)
- Séparer clairement **Tester le module** (bandeau 2) vs **Exécuter le flux**
  (header / logs rail)

**Out**

- Config nœud dans le rail droit
- Deux formulaires divergents (dock ≠ expanded) — **interdit**
- Refonte catalogue, runner, expressions (FT-11)
- Console / logs d’exécution flux dans le bandeau 2
- Tauri / desktop
- i18n complète (labels FR v0 ; EN = FT-08)

## État actuel (baseline à remplacer)

| Élément | Aujourd’hui | Problème vs FT-12 |
|---------|-------------|-------------------|
| Édition nœud | Popup flottante `node-popup` (drag, resize, maximize) | Flotte sur le canvas ; pas de bandeau 2 dédié |
| Test process | Onglet **Test** dans `ProcessPanel` | Aperçu caché derrière un onglet pendant l’édition |
| Test I/O | Onglets Test source/cible dans la popup | OK fonctionnellement ; à migrer bandeau 2 |
| Rail droit | info / logs / design | Déjà conforme (pas de config nœud) — **garder** |
| Palette gauche | Liste modules | Hors scope layout shell — **garder** |
| Dirty nav | `beforeNavigate` + `beforeunload` | Hors shell ; **ne pas casser** |

Fichiers pivots :

| Fichier | Rôle actuel / cible |
|---------|---------------------|
| `frontend/src/routes/flows/[id]/+page.svelte` | Orchestre page ; **retirer** markup `node-popup` |
| `frontend/src/lib/editor/config/ProcessPanel.svelte` | Config process ; retirer onglet Test (va bandeau 2) |
| `frontend/src/lib/editor/shell/*` | **À créer** — shell dock + expanded |
| `frontend/src/lib/editor/catalog.ts` | `tabs` / `schemaOut` — source de vérité onglets |

## Concepts & modèle de données

### Zoning studio

```
┌────────────┬──────────────────────────────┬─────────────┐
│ Palette    │           Canvas             │ Rail flux   │
│ modules    │                              │ info/logs/  │
│            │                              │ erreurs     │
├────────────┴──────────────────────────────┴─────────────┤
│ Bandeau 1 — Édition module                              │
│   header: icône · type · nom · [Tester] [Agrandir] [×]  │
│   corps: onglets selon famille (sans Test)              │
├─────────────────────────────────────────────────────────┤
│ Bandeau 2 — Aperçu / Test module                        │
│   preview lignes · schema_drift · erreur actionnable    │
└─────────────────────────────────────────────────────────┘
```

Mode **Agrandir** : même arbre de composants dans une surface modale
redimensionnable (drag titre + poignée coin). **Réduire** restaure le dock avec
le même onglet / scroll logique.

Hauteurs : le canvas occupe `flex: 1` ; les bandeaux sont **sous** le stage, pas
en overlay opaque sur le graphe (sauf mode expanded).

### État UI

| Champ | Type | Rôle |
|-------|------|------|
| `selectedNodeId` | `string \| null` | Nœud édité ; `null` → empty state |
| `editBandCollapsed` | `boolean` | Repli bandeau 1 |
| `previewBandCollapsed` | `boolean` | Repli bandeau 2 |
| `editBandHeight` | `number` (px) | Clamp ex. 140–55 % de la hauteur stage |
| `previewBandHeight` | `number` (px) | Clamp ex. 100–40 % stage |
| `editorMode` | `'docked' \| 'expanded'` | Conteneur |
| `expandedRect` | `{ x, y, w, h }` | Géométrie mode agrandi |
| `activeConfigTab` | string | Onglet bandeau 1 (hors Test) |
| Form state | bindings page / store | **Une seule** copie (expression, mappings…) |

Dock et expanded ne changent que le **conteneur**, jamais le modèle de formulaire.

### Contenu bandeau 1 (Édition)

Onglets **sans** Test (Test = action → bandeau 2) :

| Famille | Onglets bandeau 1 |
|---------|-------------------|
| Source | Connexion · Champs |
| Cible | Connexion · Colonnes · Assignation |
| Process (filtre, transform, agrégat, tri, dédup, join, script) | Entrants · Config (libellé `configTabLabel` FT-11) |
| Switch / if_else | Entrants · Branches |

Header bandeau 1 (contrôles autosuffisants) :

- Icône module + libellé type (lecture)
- Champ **Nom** (ou titre éditable compact)
- **Tester** (primary locale du shell module)
- **Agrandir** / **Réduire**
- **×** = clear sélection (pas supprimer le nœud ; supprimer reste footer / Delete)

### Contenu bandeau 2 (Aperçu / Test)

- Zone résultat de `POST /api/flows/:id/nodes/:nodeId/test` (FT-11)
- États : idle (vide court) · busy · erreur près du bandeau · succès
- Afficher : `message`, table `fields`×`rows` (limit v0 = 20), `schema_drift`
  (added / removed) si présent
- **Pas** de logs d’exécution flux ici

### Comportements

1. Sélection nœud → `selectedNodeId` ; déplier bandeau 1 si replié ; focus utile
2. Désélection / × header → empty state ; bandeaux peuvent rester ouverts (vides)
3. Escape : si `expanded` → `docked` ; sinon si focus dans shell → clear sélection
   (voir décisions ouvertes)
4. **Agrandir** / **Réduire** bascule `editorMode` sans reset formulaire ni onglet
5. Poignées de resize horizontales : canvas ↔ bandeau 1 ↔ bandeau 2
6. Mapping / Script : bouton Agrandir bien visible (Fitts) — **pas** de texte d’aide
7. Rail droit indépendant : ouvrir Logs n’altère pas `editorMode`
8. Dirty graphe / confirm nav : inchangé (FT-08 / FT-11)

### Clavier (v0)

| Raccourci | Action |
|-----------|--------|
| Escape | Réduire expanded, puis clear sélection (ordre) |
| Ctrl/Cmd+Enter | Tester le module (si sélection) |
| Delete / Backspace | Supprimer nœud (existant) — **pas** fermer le shell seul |

### Découpage code cible

| Pièce | Emplacement |
|-------|-------------|
| Shell dock + expanded | `frontend/src/lib/editor/shell/ModuleEditorShell.svelte` |
| Bandeau édition | `…/shell/ModuleEditBand.svelte` |
| Bandeau aperçu | `…/shell/ModulePreviewBand.svelte` |
| Prefs hauteurs | `…/shell/prefs.ts` (sessionStorage) |
| Config process | `lib/editor/config/ProcessPanel.svelte` (**sans** onglet Test) |
| Config I/O | Factoriser hors page si pas déjà fait (`SourcePanel.svelte`, `TargetPanel.svelte`) |
| Page flux | Sélection, dirty, run flux, rail ; **plus** de markup `node-popup` |

Migration : brancher le shell → retirer `node-popup` dans la **même** slice (pas de
double domicile prolongé — leçon archive 14).

### Prefs UI

```
sessionStorage key: borderflow.module-editor.{flowId}
{
  editBandHeight, previewBandHeight,
  editBandCollapsed, previewBandCollapsed,
  expandedRect
}
```

Pas de secrets, pas de `config` nœud, pas de tokens.

## Contrats (API REST / gRPC / events UI)

### API

Aucun endpoint nouveau. Réutilise FT-11 :

```
POST /api/flows/:id/nodes/:nodeId/test
Body: { graph?, use_sample?, limit? }
→ { ok, message, preview?: { fields, rows }, schema_drift?: { added, removed } }
```

Run flux reste `POST /api/flows/:id/run` (header studio / panneau Logs).

### Events UI internes (indicatifs, pas de bus obligatoire v0)

| Event | Payload | Effet |
|-------|---------|--------|
| `module-select` | `nodeId \| null` | Met à jour shell |
| `module-test-request` | `nodeId` | Appel test + bandeau 2 |
| `editor-expand` / `editor-collapse` | — | `editorMode` |

### Props shell (contrat composant)

```ts
// ModuleEditorShell — sketch
{
  selectedId: string | null;
  moduleKind: ModuleKind | null;
  // slots / children : edit body + bindings fournis par la page
  testBusy: boolean;
  testPreview: string | null;
  testError: string | null;
  onTest: () => void;
  onClearSelection: () => void;
  onDeleteNode: () => void; // optionnel footer
}
```

## Règles métier & sécurité

- **Une seule maison** pour configurer un nœud (skill UX + archive 14)
- Canvas non étranglé : hauteurs bandeaux clampées ; repli en un clic
- a11y : focus trap en mode expanded ; `aria-label` Agrandir / Replier / Tester /
  Fermer ; Escape documenté
- Pas de secrets dans le shell ni le storage hauteurs
- Erreurs de test **près** du bandeau 2 (pas toast seul)
- Flash câblage canvas (FT-11) reste au niveau stage, pas dans le shell

## Plan de slices (ordre de code)

1. **Scaffold shell** : `ModuleEditorShell` dock vide + empty state + prefs hauteurs
2. **Brancher édition** : source / cible / process dans bandeau 1 ; retirer onglet
   Test de `ProcessPanel`
3. **Bandeau 2** : Tester + preview / drift / erreur
4. **Mode Agrandir** : même contenu, resize, Escape → dock
5. **Retirer `node-popup`** + nettoyer CSS / état popup legacy
6. **Polish** : raccourcis, focus, clamps, non-régression mapping Exact/Approx/drag

## Critères d’acceptation

- [x] Rail droit : aucune config de module (info / logs / design flux seulement)
- [x] Sélection d’un nœud → bandeau 1 avec le bon panneau (source / cible / process)
- [x] Bandeau 1 **sans** onglet Test ; action **Tester** alimente le bandeau 2
- [x] Bandeau 2 : succès (lignes), erreur actionnable, `schema_drift` si présent
- [x] Les deux bandeaux sont redimensionnables et repliables ; prefs restaurées
      au rechargement de la page flux
- [x] **Agrandir** : surface ≥ ~70 % du stage, redimensionnable ; **Réduire**
      restaure le dock avec le même état formulaire et le même onglet
- [x] Aucune popup flottante legacy `node-popup` en parallèle
- [x] Empty state sans sélection : ≤ 1 ligne, pas de formulaire fantôme
- [x] Mapping cible (Exact / Approx. / drag) et process config FT-11 inchangés
      fonctionnellement
- [x] UX : onglets ≤ 1–2 mots ; pas de paragraphe d’aide dans le shell
- [x] Dirty navigation / run flux / design-issues : non régressés

Implémentation : `frontend/src/lib/editor/shell/*`, `IoPanel.svelte`, page flux sans `node-popup`.

## Décisions ouvertes

- Hauteurs par défaut exactes — **proposition** : édition 280 px, aperçu 160 px
- Auto-expand (`editorMode = expanded`) à l’ouverture Assignation / Script ?
  **Recommandation v0** : non (bouton Agrandir suffit)
- Escape : ferme seulement expanded, ou aussi la sélection ? **Proposition** :
  expanded d’abord, second Escape clear sélection
- Bandeau 2 : visible dès la sélection (vide) ou replié jusqu’au premier Test ?
  **Proposition** : visible, collapsed optionnel via prefs
- Factoriser Source/Target panels dans la même PR que le shell ou slice suivante ?

## Références archive

**Garder**

- Un seul domicile pour la config nœud (`archive/analyse/14-ux-disposition.md`)
- Panneaux redimensionnables ; canvas non amputé par un inspecteur fixe étroit
- Data preview / test par nœud (esprit T-094 / ux-analyse)
- Onglets config courts (retour_05)
- Accent unique sur l’action primaire locale (Tester module ≠ Exécuter flux)

**Éviter**

- Config à la fois à droite **et** en bas / popup
- Inspecteur droit fixe trop étroit pour le mapping
- Tiroir bas dont la hauteur « saute » selon l’onglet sans contrôle utilisateur
- Aide textuelle longue dans le shell
- Reporter le layout archive tel quel (double domicile inspecteur + drawer)

**Fichiers**

- `archive/ux-analyse.md`
- `archive/analyse/14-ux-disposition.md`
- `archive/retour_test_05.md`, `06.md`
- `.cursor/skills/ux-frontend/SKILL.md`
- Impl à remplacer : `node-popup` dans `frontend/src/routes/flows/[id]/+page.svelte`
- Contrats modules : [11-modules-edition.md](11-modules-edition.md)
