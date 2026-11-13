# FT-07 — Exécutions & ops (API + modèle)

- Statut: done
- Owner: Backend (+ Engine pour run réel)
- Liens archive: spec §17–19, §22–25 ; retours ops/logs/planifs
- UI studio (historique par flux) : [FT-13](13-historique-flux-studio.md)
- UI Ops (historique global) : [FT-14](14-ops-historique-global.md)
- Campagne tests / erreurs / perf : [FT-15](15-campagne-tests-executions.md)

## Objectif

Persister, lancer, suivre et exposer les **exécutions** (file simple, statuts,
logs, cancel). Les surfaces UI studio / Ops (FT-13 / FT-14) consomment **le
même** contrat REST.

v0 vise l’**historique visible** et les asserts de campagne (FT-15) — pas encore
la planification ni le run public publié.

## Périmètre / Non-objectifs

**In (v0)**

- Run manuel studio : `POST /api/flows/:id/run`
- Chaque run crée une **`execution` persistée** immédiatement
  (`queued` → `running` → terminal), même si le worker reste sync un temps
- Statuts : `queued` / `running` / `succeeded` / `failed` / `cancelled`
  (`failed` uniquement — pas de statut `error`)
- Persistance `executions` + événements / logs stockés (arbre)
- Endpoints : liste filtrable, détail, logs, cancel
- File d’attente simple (une instance API / worker)
- Polling UI (pas de WebSocket obligatoire)

**Out (v0) — slices suivantes** (rester documenté ici, hors critères ready v0)

- CRUD `schedule_presets` / `schedules`
- `POST /api/pipelines/:slug/run` (pipeline publié / token)
- Debug pas-à-pas / breakpoints
- Workers distribués ; WebSocket
- UI studio / Ops (→ FT-13, FT-14)
- Explorateur logs avancé (facettes, alertes)

## Concepts & modèle de données

### `executions`

Une ligne = un run :

| Champ | Notes |
|-------|--------|
| `id` | UUID |
| `flow_id` | FK flux (filtre liste **figé** : `flow_id`, pas `template_id`) |
| `environment_id` / tenancy | Périmètre FT-02 |
| `status` | enum ci-dessus |
| `trigger` | `manual` \| `api` \| `schedule` (v0 : surtout `manual`) |
| `started_at` / `finished_at` | `finished_at` null si non terminal |
| `error_summary` | texte court si `failed` (aussi pour FT-15) |
| `created_by` | user ou système |
| `params` | JSON entrée optionnel |

### Logs / events

Arbre minimal (réponse `GET …/logs`) :

```json
{
  "execution_id": "…",
  "status": "failed",
  "error_summary": "…",
  "nodes": [
    {
      "node_id": "…",
      "node_type": "filter",
      "label": "…",
      "status": "succeeded",
      "events": [
        { "at": "…", "level": "info", "message": "…" }
      ]
    }
  ]
}
```

Bornes v0 : plafonner le nombre d’events stockés / renvoyés (ex. 5 000 / run) ;
refus ou troncature documentée si dépassement.

## Contrats (API REST / gRPC / events UI)

```
POST /api/flows/:id/run
→ { "id": "…", "status": "queued" }   # immédiat

GET  /api/executions
     ?flow_id=&status=&trigger=&from=&to=&limit=&cursor=

GET  /api/executions/:id
GET  /api/executions/:id/logs
POST /api/executions/:id/cancel
```

Liste — champs min. item (aligné FT-14) :

```json
{
  "items": [
    {
      "id": "…",
      "flow_id": "…",
      "flow_name": "…",
      "status": "running",
      "trigger": "manual",
      "started_at": "…",
      "finished_at": null,
      "error_summary": null,
      "created_by": "…"
    }
  ],
  "next_cursor": "…"
}
```

- Cancel sur `queued` / `running` → `cancelled` ; sinon 4xx clair
- API → Engine (FT-05) quand disponible ; v0 peut exécuter dans l’API tant que
  le contrat `execution` + logs est respecté
- UI : polling liste / détail tant que non terminal (FT-13 / FT-14)

## Règles métier & sécurité

- RBAC : Editor+ run / cancel ; Viewer+ lecture liste / détail / logs
- Tenancy FT-02 : pas de fuite cross-workspace
- Secrets absents ou masqués dans logs (FT-03, FT-09)
- Rate limit list/poll / run
- Rétention configurable plus tard ; v0 = bornes taille / nombre d’events

## Critères d’acceptation (v0)

- [x] `POST /api/flows/:id/run` crée une `execution` et renvoie `{ id, status }` immédiat
- [x] Statut progresse jusqu’à un terminal (`succeeded` \| `failed` \| `cancelled`)
- [x] `GET /api/executions` paginé ; filtres `flow_id` et `status` OK
- [x] `GET …/logs` renvoie l’arbre exécution → nœuds → events
- [x] `POST …/cancel` sur `queued` / `running` → `cancelled`
- [x] `failed` renseigne `error_summary` non vide
- [x] Aucun secret en clair dans le payload logs
- [x] Borne events appliquée (pas de dump illimité)

## Décisions ouvertes (hors v0 historique)

- Auth du futur endpoint pipeline publié : JWT vs token pipeline
- Reprise checkpoint (hors v0 UI)
- Passage sync → file async réelle (transparent pour le contrat REST)

## Références archive

- `archive/spec-integrateur-v2.md` §17–19, §23–24
- `archive/retour_test_01.md`, `04.md`, `05.md`
- `archive/integrateur-api/src/scheduler.rs`, `handlers/executions.rs`
- **Garder** : run + id immédiat ; cancel ; logs par nœud ; statut `failed`
- **Éviter** : recopier handlers archive ; statut `error`
- **À redécider** : token pipeline ; schedules (slice suivante)
