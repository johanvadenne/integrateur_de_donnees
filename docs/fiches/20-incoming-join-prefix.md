# FT-20 — Entrants (sélection) + préfixe jointure

- Statut: ready — **v0 livré**
- Owner: Backend (runner) + Frontend
- Liens : [FT-18](18-studio-module-ux-pass.md), [FT-11](11-modules-edition.md)

## État livré (v0)

| Attendu fiche | Réalité |
|---------------|---------|
| `incoming_*` honoré au run | `apply_incoming` avant filter/transform/sort/dedupe/aggregate/switch/if_else/script |
| include vide → erreur | `BadRequest` + warning design-issues UI |
| Join préfixe off | Aucune colonne `prefix_*` inventée |
| Join préfixe on | `right_prefix` ; UI remplit avec **label** du producteur `right` |

**Reste** : néant pour v0. Campagne : `tests/campaign/ft20_incoming.sh`
  (skip si API down).

## Objectif

Honorer au **run** la sélection des champs entrants, et figer le **préfixe de
jointure** : off = aucun préfixe fantôme ; on = défaut = label du nœud branché
sur le port `right`, éditable.

## Périmètre / Non-objectifs

**In**

- Appliquer `incoming_mode` + `incoming_fields` dans le runner **avant** le cœur
  du nœud process : filter, transform, sort, deduplicate, aggregate, switch,
  if_else, script
- Join :
  - `prefix_right: false` → aucune colonne right préfixée
  - `prefix_right: true` → préfixe `right_prefix` (string normalisée)
  - UI : si coche on et préfixe vide → remplir avec le **label** du producteur
    sur le port `right`
- Design-issues : warning si `include` avec liste vide
- Tests runner (include, exclude, préfixe)

**Out**

- Redesign UI entrants (fait FT-18)
- Cast / rename global de schéma

## Concepts & modèle de données

### Incoming

```json
{
  "incoming_mode": "all" | "include" | "exclude",
  "incoming_fields": ["col_a", "col_b"]
}
```

| Mode | Effet |
|------|--------|
| `all` | inchangé (défaut) |
| `include` | ne garder que les colonnes listées (ordre = liste) |
| `exclude` | toutes sauf listées |

- Champ listé absent du batch → ignoré (pas d’erreur)
- `include` + liste **vide** → `BadRequest` explicite (figé)

Helper : `apply_incoming(table, cfg)` dans `api/src/runner.rs`.

### Join préfixe

```json
{
  "prefix_right": true,
  "right_prefix": "Clients_droite"
}
```

| `prefix_right` | Effet |
|----------------|--------|
| `false` | colonnes right **sans** préfixe (même en collision de noms) |
| `true` | colonnes right → `{right_prefix}_{name}` |

Collision de noms avec préfixe off : acceptée v0 (headers dupliqués possibles).

## Contrats (API REST / gRPC / events UI)

- Aucun nouvel endpoint
- Run + test nœud : mêmes règles incoming

## Critères d’acceptation

- [x] `incoming_mode: include` réduit les colonnes au run (assert headers)
- [x] `exclude` retire les colonnes listées
- [x] `all` = comportement inchangé
- [x] include vide → erreur claire (pas de succès)
- [x] Join `prefix_right: false` → aucune colonne `*_…` inventée
- [x] Join `prefix_right: true` + préfixe vide UI → prérempli **label** module right
- [x] Préfixe éditable persisté et honoré par `join_tables`
- [x] ≥ 2 tests auto (incoming + join prefix)
- [x] Campagne : scénarios include / exclude / préfixe (`tests/campaign/ft20_incoming.sh`)

## Décisions figées

- include vide = erreur
- Défaut préfixe UI = **label du nœud** sur `right` (pas `"right"` littéral)
- Collision préfixe off acceptée v0

## Références

- `ProcessPanel`, `+page.svelte` (`defaultJoinPrefix`, persist)
- `api/src/runner.rs` (`apply_incoming`, `join_tables`, `resolve_right_prefix`)
