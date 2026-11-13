# FT-04 — Pipelines / templates (flux)

- Statut: ready
- Owner: Backend + Frontend
- Liens archive: spec §15–16, retours studio

## Objectif

Définir le modèle de **flux** (graphe versionné), publication, brouillon local,
import/export.

## Périmètre / Non-objectifs

**In (v0 — slice actuelle)**

- Flux rattaché à un **dossier** (hiérarchie FT-02)
- CRUD : name, description, graph JSON `{ nodes, edges }`
- Droits = ceux du dossier parent

**In (slices suivantes)**

- Versions immuables + « latest » éditable
- Publication (exécutable via API / triggers)
- Brouillon local (dirty) avec indicateur UI
- Import / export JSON avec erreur explicite si invalide
- Variables pipeline (constante / entrée appel / sortie)

**Out**

- Collab multi-curseur
- Diff visuel riche entre versions (plus tard)

## Concepts & modèle de données

- Table `flows` : `folder_id`, métadonnées, `graph` JSONB,
  `published`, `published_version`, `published_at`
- Table `flow_versions` : snapshot graph + message à chaque publish
- Clean break vs archive (`templates` sous `project_id`)

## Contrats (API REST)

```
GET/POST /api/folders/:id/flows
GET/PUT/DELETE /api/flows/:id
POST /api/flows/:id/publish
POST /api/flows/:id/unpublish
GET  /api/flows/:id/versions
```

À venir :

```
POST /api/flows/import
GET  /api/flows/:id/export
POST /api/pipelines/:slug/run    # si publié (détail FT-07)
```

## Règles métier & sécurité

- Lecture / écriture via ACL du dossier parent
- Template publié (plus tard) : suppression interdite tant que publié / dépendances
- Pas d’exécution de code à l’import JSON (données seulement)

## Critères d’acceptation

- [x] Créer / lister / ouvrir / supprimer un flux dans un dossier
- [x] Versionner un flux (`flow_versions` à chaque publish)
- [x] Publish / unpublish avec indicateur visuel (studio + board)
- [ ] Import JSON invalide → message d’erreur
- [ ] Export téléchargeable
- [ ] Hash : save no-op si contenu inchangé
- [x] Confirmation avant perte de brouillon (navigation / refresh — FT-23)

## Décisions ouvertes

- Format exact JSON du graphe — **clean break** (nodes/edges v0)

## Références archive

- `archive/spec-integrateur-v2.md` §15–16
- `archive/retour_test_01.md`, `04.md`, `05.md`
- `archive/integrateur-api/docs/api.md`
