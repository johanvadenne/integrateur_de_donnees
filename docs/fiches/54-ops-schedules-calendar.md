# FT-54 — Ops schedules calendrier

- Statut: ready — **v0**
- Owner: Frontend
- Liens : [FT-46](46-ops-schedules.md), [FT-38](38-flow-schedules.md)

## Objectif

Vue **calendrier mensuel** sur `/ops/schedules` : occurrences dérivées des `cron_expr`
(côté client, UTC) + affichage `next_run_at` / `last_run_at` renvoyés par l’API.

## Périmètre

- Bascule **Liste** / **Calendrier** (conserve filtres enabled + actions FT-46).
- Grille mois (lundi en tête de semaine), navigation mois précédent / suivant / aujourd’hui.
- Calcul client des minutes qui matchent l’expression (5 champs type `*/15 * * * *`, ou 6/7 champs avec seconde comme l’API Rust).
- Surlignage de l’occurrence alignée sur `next_run_at` API (à la minute UTC).
- Tableau sous le calendrier : prochain / dernier run API, pause / activer / supprimer / lien exécutions.

## Hors scope

- Édition cron depuis Ops (reste studio flux FT-38).
- iCal export, fuseau par utilisateur, drag-and-drop.
- Dépendance npm cron dédiée (parse minimal TypeScript + tests Vitest).

## Contrats UI

- Données : `GET /api/environments/{id}/schedules` (inchangé FT-46).
- Actions : `PATCH` / `DELETE` schedule (inchangé).

## Critères d'acceptation

- [x] Toggle liste / calendrier sur `frontend/src/routes/ops/schedules/+page.svelte`
- [x] Occurrences du mois visible calculées depuis `cron_expr` (5 champs)
- [x] `next_run_at` et `last_run_at` visibles en vue calendrier
- [x] Pause / activer / supprimer inchangés
- [x] Tests unitaires `frontend/src/lib/schedules/cronOccurrences.test.ts`

## Références

- Normalisation 5↔6 champs : `api/src/schedules.rs` (`parse_cron`)
- Liste Ops : [FT-46](46-ops-schedules.md)