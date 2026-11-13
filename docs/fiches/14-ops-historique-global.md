# FT-14 — Page Ops : historique global des exécutions

- Statut: done
- Owner: Frontend (+ Backend via FT-07)
- Liens archive: retour_test_01/04/05 ; analyse/14-ux-disposition ; spec §18–19, §24
- Complète : [07-execution-ops.md](07-execution-ops.md), [08-studio-frontend.md](08-studio-frontend.md)
- Dépend de : FT-07 (API), FT-01 (RBAC), FT-02 (périmètre org/workspace)
- Lié : [13-historique-flux-studio.md](13-historique-flux-studio.md)
- Campagne : [FT-15](15-campagne-tests-executions.md)

## Objectif

Faire de **Ops** la surface principale pour **toutes** les exécutions de
l’environnement (workspace courant) : lister, filtrer, ouvrir un détail
(graphe simplifié + logs), annuler, naviguer vers le flux studio.

Pendant les campagnes FT-15, Ops doit rendre visibles les `failed` et
`error_summary` sans ambiguïté.

## Périmètre / Non-objectifs

**In**

- Landing Ops = **liste des exécutions**
- Routes :
  - `/ops` → redirect ou alias liste
  - `/ops/executions` → liste globale
  - `/ops/executions/:id` → détail
- Liste paginée selon RBAC / tenancy
- Colonnes v0 : statut, flux (nom + lien studio), déclencheur, démarré /
  terminé / durée, initié par, `error_summary` si `failed`
- Filtres : statut, flux, déclencheur, plage temporelle — contrôles **lisibles**
  (contraste ; pas de fond « transparent » illisible)
- Polling liste (et détail si non terminal) : intervalle court s’il existe un
  item non terminal, sinon plus lent (ex. 2s / 10s)
- Détail :
  - En-tête statut + **Cancel** (si `queued` / `running`) — Cancel **au détail**,
    pas obligatoire en ligne liste
  - **Graphe lecture seule simplifié** v0 : liste topologique ou mini-canvas
    (pas d’obligation Rete complet)
  - Logs arborescents (contrat FT-07)
  - Lien « Ouvrir dans le studio » → `/flows/:id` (+ deep-link nœud si connu)
- Export logs simple (texte / JSONL borné)
- Deep-link depuis FT-13 : `/ops/executions/:id`

**Out**

- Historique scopé au flux ouvert (→ FT-13)
- UI planifications (`/ops/schedules`) — slice ultérieure (API hors FT-07 v0)
- WebSocket ; multi-workers ; explorateur logs avancé
- Admin / secrets

## Concepts & modèle de données

Même `execution` + logs (FT-07).

```
GET /api/executions?status=&flow_id=&trigger=&from=&to=&limit=&cursor=
GET /api/executions/:id
GET /api/executions/:id/logs
POST /api/executions/:id/cancel
```

Réponse liste : schéma FT-07 (items + `next_cursor`).

## Contrats (API REST / events UI)

- Client HTTP partagé avec FT-13 (`lib/api`)
- Factoriser badge statut / liste / arbre logs avec FT-13 si coût faible
- Ops ajoute le **rendu graphe simplifié** au détail

## Règles métier & sécurité

- Viewer+ : lecture ; Editor+ : cancel
- Run depuis Ops non requis v0 (run = studio)
- Pas de secrets dans logs / export
- Rate limit list/poll côté API
- Affichage clair des échecs pour FT-15 (`failed` + `error_summary`)

## Critères d’acceptation

- [x] `/ops` (ou `/ops/executions`) = liste des exécutions
- [x] Liste : statut, flux, déclencheur, horodatage (+ erreur courte si échec)
- [x] Filtres statut + flux OK ; contrôles contrastés
- [x] Polling : `running` → terminal sans refresh manuel
- [x] Détail : graphe **simplifié** lecture seule + logs arbre
- [x] Cancel **depuis le détail** si `queued` / `running`
- [x] Lien studio depuis ligne ou détail
- [x] Run studio visible dans Ops après au plus un cycle de poll
- [x] Viewer ne cancel pas ; Editor+ cancel OK (API `Forbidden` / write)

## Décisions figées (ex-ouvertes)

- Graphe détail v0 = **simplifié** (topo / mini), pas Rete full obligatoire
- Cancel = **détail** (ligne liste optionnelle plus tard)
- Planif UI = hors FT-14
- Auth token pipeline publié = hors historique (FT-07 slice suivante)

## Références archive

- `archive/retour_test_01.md`, `04.md`, `05.md`
- `archive/analyse/14-ux-disposition.md`
- **Garder** : exécutions first, poll, arbre, export simple, filtres lisibles
- **Éviter** : dashboard marketing vide ; fond transparent sur filtres
