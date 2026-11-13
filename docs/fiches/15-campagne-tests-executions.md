# FT-15 — Campagne de tests exécutions (masse, erreurs, perf)

- Statut: done
- Owner: QA (+ Backend / Frontend pour corrects)
- Liens archive: analyse/12-plan-tests-moteur ; retour_test_* ; FT-07/11/13/14
- Dépend de : [FT-07](07-execution-ops.md) (API), [FT-13](13-historique-flux-studio.md),
  [FT-14](14-ops-historique-global.md) (visibilité), [FT-11](11-modules-edition.md)
- Durcissement / maintenance : [FT-16](16-campagne-durcie.md)
- Après : historique **visible** (07+13+14) — cette fiche = filet de validation

## Objectif

Campagne **reproductible** : volume réel, matrice d’erreurs / modules process,
N runs, RBAC Viewer, asserts **contenu** des fichiers cibles — pas seulement
`status=succeeded`.

## Périmètre / Non-objectifs

**In**

- Taxonomie E_* + un scénario par code (sauf skip explicite)
- Un flux happy + un échec par module process : sort, aggregate, dedupe,
  switch, if_else (+ filter/transform/join via S1–S5)
- Volume ≥ 10k lignes ; fixture gros fichier pour cancel fiable (S6)
- S7 = 20 runs séquentiels ; S8 = parallèles multi-flux
- Compte **Viewer** seedé (`viewer@borderflow.local`) + grants lecture seule
- Assert CSV : fichier écrit, header, min lignes
- Smoke UI routes (optionnel) + asserts API surfaces FT-13/14
- Flux campagne **persistés avec `graph`** (nœuds + edges + positions) —
  ouvrables dans le studio, pas seulement exécutables via body de `POST …/run`

**Out**

- Chaos multi-région ; benchmarks marketing ; couverture WASM complète (FT-05)

## Concepts & modèle de données

### Taxonomie d’erreurs (v0)

| Code | Exemple déclencheur |
|------|---------------------|
| `E_GRAPH` | edges vides / flux invalide |
| `E_CONN` | `connection_id` inconnu |
| `E_IO` | path relatif inexistant |
| `E_EXPR` | filtre / if_else syntaxe cassée |
| `E_JOIN` | clés join vides |
| `E_MAP` | `mappings: []` sur cible |
| `E_CANCEL` | cancel pendant gros run |
| `E_RBAC` | Viewer run/cancel → 403 |
| `E_SCRIPT` | nœud script (FT-05 absent) |
| `E_LIMIT` | skip si non forcé |

Matching v0 : préfixe / présence dans `error_summary` (ex. `E_IO: …`).

### Scénarios

| ID | Contenu |
|----|---------|
| S1 | Happy filter+transform — **assert CSV** |
| S2 | Join — **assert CSV** |
| MOD-* | sort / aggregate / dedupe / switch / if_else — ok + fail |
| S3–S5 | E_IO, E_EXPR, E_JOIN |
| + | E_GRAPH, E_MAP, E_CONN, E_SCRIPT |
| S6 | Cancel sur `volume_big.csv` (spam cancel) |
| S7 | 20 runs séquentiels même `flow_id` |
| S8 | 5 runs parallèles sur 2 flux |
| S9 | Viewer list OK ; run/cancel 403 |
| S10 | ≥10k lignes ; durée mesurée ; assert CSV |

### Perf / volume

| Mesure | Cible |
|--------|--------|
| `volume_10k.csv` | ≥ 10 000 lignes |
| `volume_big.csv` | ~25 Mo / dizaines de k lignes (S6) |
| S10 | alerte si > 60 s |

### Harness

```bash
./tests/campaign/gen_volume.sh          # fixtures
./tests/campaign/run_ft15.sh            # campagne
# optionnel : SKIP_UI=1 pour ignorer smoke front
```

- Compte admin démo : `demo@borderflow.local` / `BorderFlow1!`
- Viewer : `viewer@borderflow.local` / `BorderFlow1!` (seed API + register campagne)
- Rapport : `tests/campaign/last-report.txt`
- Flux : dossier studio **Campagne FT-15**
- Création : `POST /api/folders/:id/flows` avec `graph` (FT-04) — l’API doit
  **persister** le graphe ; le harness fait aussi un `PUT` de secours

### Piège connu (corrigé)

Un run avec `{ graph }` dans `POST …/run` peut réussir alors que le flux en base
est vide (`nodes: []`) si `create_flow` ignore `graph`. La campagne exige les
deux : exécution OK **et** canvas studio non vide.

## Critères d’acceptation

- [x] Taxonomie E_* couverte (E_LIMIT skip si absent)
- [x] Modules process : happy + fail chacun
- [x] S1/S2/S10 : fichier cible + header + lignes
- [x] S6 : `cancelled` sur gros fichier (fail si succeeded trop vite)
- [x] S7 : ≥ 20 exécutions même `flow_id`
- [x] S8 : parallèles multi-flux visibles Ops
- [x] S9 : Viewer seedé, run/cancel refusés, list OK
- [x] Surfaces FT-13/14 via API ; smoke UI routes optionnel
- [x] Flux créés par la campagne : `GET /api/flows/:id` → `graph.nodes.length > 0`
      (sauf scénarios E_GRAPH volontairement dégénérés)

## Décisions ouvertes

- Exposer `error_code` machine dans l’API
- CI : S1–S5+RBAC en PR ; S6/S10 nightly

## Références archive

- `archive/analyse/12-plan-tests-moteur.md` ; `archive/retour_test_*.md`
