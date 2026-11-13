# FT-16 — Durcir la campagne de tests (flux)

- Statut: ready — **implemented** (P3 FT-24)
- Owner: QA (+ Backend / Frontend)
- Liens : [FT-15](15-campagne-tests-executions.md), [FT-07](07-execution-ops.md),
  [FT-11](11-modules-edition.md), [FT-13](13-historique-flux-studio.md),
  [FT-14](14-ops-historique-global.md), [FT-19](19-filtre-langages-editeur.md),
  [FT-21](21-script-runtime.md), [FT-25](25-rust-user-runtime.md)
- Harness : `tests/campaign/`

## Objectif

Passer d’un **smoke** à une campagne **digne de valider** modules process,
erreurs attendues, volume, N runs et RBAC — avec asserts **contenu** (CSV) et
rapport reproductible. Cette fiche est le contrat d’exécution / maintenance de
la campagne au-delà du socle FT-15.

## Périmètre / Non-objectifs

**In**

- Fixtures volume : `volume_10k.csv` (≥ 10k lignes), `volume_big.csv` (~25 Mo)
  via `gen_volume.sh`
- Happy + fail par module process : `sort`, `aggregate`, `deduplicate`,
  `switch`, `if_else` (en plus de filter / transform / join S1–S5)
- Taxonomie complète jouable : `E_GRAPH`, `E_CONN`, `E_IO`, `E_EXPR`, `E_JOIN`,
  `E_MAP`, `E_CANCEL`, `E_RBAC`, `E_SCRIPT`, `E_LIMIT` (skip si non forcé)
- P3 : filter/script **javascript / python / rust** (ok + `E_EXPR` / `E_SCRIPT`)
- Round-trip **csv → jsonl**
- S6 cancel **fiable** sur gros fichier (filtre JS un peu lourd + spam cancel)
- S7 = **20** runs séquentiels ; S8 = runs parallèles multi-flux
- Compte Viewer seedé ; `assert_csv` ; graphes persistés ; rapport

**Out**

- Chaos multi-région ; perf marketing vs concurrents
- Remplacer les tests unitaires Rust (`expr`, runner)
- Couverture UI E2E complète (smoke routes optionnel)

## Concepts & modèle de données

### Layout harness

```
tests/campaign/
  gen_volume.sh       # génère fixtures volume
  run_ft15.sh         # campagne principale (nom historique)
  smoke_ui.mjs        # smoke routes optionnel
  fixtures/           # volume_*.csv (+ petits jeux)
  out/                # sorties CSV / JSONL des runs
  last-report.txt     # PASS / FAIL / SKIP
  README.md
```

### Matrice minimale (doit rester verte)

| Bloc | Exigence |
|------|----------|
| S1 / S2 | `succeeded` + CSV |
| MOD-* | sort, aggregate, dedupe, switch, if_else : ok + fail |
| E_* | au moins un run `failed` avec summary reconnaissable |
| P3 | filter/script JS+Py+Rust ok + E_EXPR/E_SCRIPT ; csv→jsonl |
| S6 | `cancelled` sur `volume_big.csv` |
| S7 | ≥ 20 items `GET /api/executions?flow_id=` |
| S8 | ≥ 2 `flow_id` distincts |
| S9 | Viewer 403 run/cancel |
| S10 | ≥ 10k lignes, durée loguée, CSV |
| Graph persisté | `GET /api/flows/:id` → `graph.nodes.length > 0` (hors E_GRAPH) |

### Codes d’erreur

Préfixes FT-15 / `classify_error_summary`. Façade API : messages
`filtre : …` → `E_EXPR`, `script : …` → `E_SCRIPT`.

## Contrats (API REST / events UI)

```bash
./tests/campaign/gen_volume.sh
./tests/campaign/run_ft15.sh
# SKIP_UI=1 pour ignorer smoke front
```

| Rôle | Email | Mot de passe |
|------|-------|--------------|
| Editor/démo | `demo@borderflow.local` | `BorderFlow1!` |
| Viewer | `viewer@borderflow.local` | `BorderFlow1!` |

## Critères d’acceptation

- [x] `gen_volume.sh` produit `volume_10k.csv` et `volume_big.csv` aux bornes
- [x] `run_ft15.sh` termine `CAMPAGNE OK` sans FAIL
- [x] MOD-sort / aggregate / dedupe / switch / if_else : ok + fail chacun
- [x] E_GRAPH, E_CONN, E_MAP couverts
- [x] S6 : `cancelled`
- [x] S7 ≥ 20 ; S8 multi-flux ; S9 Viewer 403
- [x] S1/S2/S10 + MOD ok : `assert_csv` OK
- [x] P3 filter/script multi-lang + E_EXPR/E_SCRIPT + csv→jsonl
- [x] README campagne décrit prérequis + lecture du rapport

## Décisions ouvertes

- Renommer `run_ft15.sh` → `run_campaign.sh` (alias compat)
- CI : sous-ensemble PR vs nightly S6/S10
- Exposer `error_code` machine (FT-07) pour asserts plus stricts

## Références

- [FT-15](15-campagne-tests-executions.md) (socle)
- `archive/analyse/12-plan-tests-moteur.md`
- **Éviter** : campagne qui ne vérifie que `status` sans contenu fichier
