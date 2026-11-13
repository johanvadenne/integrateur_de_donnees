# FT-13 — Historique d’exécutions du flux (studio)

- Statut: done
- Owner: Frontend (+ Backend via FT-07)
- Liens archive: retour_test_01/04/05 ; analyse/14-ux-disposition ; spec §18–19, §24
- Complète : [07-execution-ops.md](07-execution-ops.md), [08-studio-frontend.md](08-studio-frontend.md), [12-module-editor-shell.md](12-module-editor-shell.md)
- Dépend de : FT-07 (API `executions`), FT-12 (rail droit = flux, pas config nœud)
- Campagne : [FT-15](15-campagne-tests-executions.md)

## Objectif

Dans le **studio**, sur un flux ouvert, permettre de voir et relire **l’historique
des exécutions de ce flux uniquement** — sans quitter l’éditeur, sans confondre
avec le test d’un module (bandeau bas FT-12).

## Périmètre / Non-objectifs

**In**

- Rail droit onglet **Logs** : deux modes clairs
  1. **Live** — journal du run en cours ou du dernier run suivi
  2. **Historique** — liste des exécutions filtrées **`flow_id`** uniquement
- Lignes compactes : statut, déclencheur, début, durée (ou « — » si running),
  `error_summary` court si `failed`
- Clic ligne → **détail dans le rail** : résumé + logs arborescents
  (même arbre FT-07, profondeur complète v0) via `GET /api/executions/:id/logs`
- Polling du statut tant que `queued` / `running`
- Lien optionnel « Voir dans Ops » → `/ops/executions/:id` (FT-14)
- Après **Exécuter** (header) : ouvrir rail Logs / mode Live ; l’exécution
  créée par `POST /api/flows/:id/run` apparaît dans Historique
- Source de vérité = API ; sessionStorage éventuellement cache UI, **pas**
  historique

**Out**

- Historique global multi-flux (→ FT-14)
- Logs / aperçu du **test module** dans ce rail (→ bandeau 2 FT-12)
- Config nœud, design-issues (Info / Design)
- Navigation forcée vers Ops pour lire un détail
- WebSocket ; workers distribués ; planifications UI

## Concepts & modèle de données

Même entité `execution` que FT-07. Filtre obligatoire :

```
GET /api/executions?flow_id=:id&limit=50&cursor=…
```

Statuts UI (FR v0) :

| API | UI |
|-----|-----|
| `queued` | En file |
| `running` | En cours |
| `succeeded` | OK |
| `failed` | Échec |
| `cancelled` | Annulé |

Déclencheurs : `manual` (studio), plus tard `api` / `schedule`.

### Zoning (rappel FT-12)

```
Rail droit Logs
├── Live       ← run courant / dernier suivi
└── Historique ← liste exécutions de CE flux
      └── détail dans le rail (arbre logs) + lien Ops optionnel
```

Bandeaux bas = édition / test **module** uniquement — **aucun** historique flux.

## Contrats (API REST / events UI)

| Action UI | API |
|-----------|-----|
| Lancer run | `POST /api/flows/:id/run` |
| Liste historique | `GET /api/executions?flow_id=` |
| Détail | `GET /api/executions/:id` |
| Logs arbre | `GET /api/executions/:id/logs` |
| Cancel | `POST /api/executions/:id/cancel` |

Events UI (front) :

- `runStarted` → rail Logs / Live + poll
- `runTerminal` → refresh Historique
- Sélection ligne → détail + logs (lazy) **dans le rail**

Fichiers pivots :

| Fichier | Rôle |
|---------|------|
| `frontend/src/routes/flows/[id]/+page.svelte` | Run + rail |
| `frontend/src/lib/ops/*` (ou équivalent) | Liste / badge / arbre logs (partage FT-14) |
| `frontend/src/lib/api` | Client typé executions |

## Règles métier & sécurité

- Viewer+ lit ; Editor+ run / cancel
- Pas de secrets dans les logs affichés
- Limite liste (ex. 50) ; pas de dump illimité
- Distinguer **test module** (FT-12) vs **exécution flux** (persistée)

## Critères d’acceptation

- [x] Historique liste uniquement les runs de ce `flow_id`
- [x] Statuts à jour via poll tant que non terminal
- [x] Clic → détail **dans le rail** + arbre logs (exécution → nœuds → events)
- [x] Run studio → exécution visible tout de suite dans Historique (et Live)
- [x] Cancel depuis le détail rail si `queued` / `running`
- [x] Lien Ops optionnel vers la même exécution
- [x] Aucun historique flux dans les bandeaux bas (FT-12)
- [x] Plus de dépendance exclusive à sessionStorage pour l’historique

## Décisions figées (ex-ouvertes)

- Détail = **rail** (pas drawer obligatoire, pas navigation Ops forcée)
- Logs studio = **même arbre** que Ops, profondeur complète v0
- Composants liste / arbre : factoriser avec FT-14 si coût faible, sinon duplicata mince OK

## Références archive

- `archive/retour_test_01.md`, `04.md`, `05.md`
- **Garder** : liste → détail, arbre, poll, filtre par flux
- **Éviter** : mélanger test module et exécution ; copier handlers archive
