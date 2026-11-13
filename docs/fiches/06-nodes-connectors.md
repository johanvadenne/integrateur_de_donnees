# FT-06 — Nœuds & connecteurs

- Statut: ready
- Owner: Engine + Frontend
- Liens archive: spec §10–13 ; retours nœuds connexion / mapping
- Complétion studio (configs, UI, runner) : [FT-11](11-modules-edition.md)

## Objectif

Catalogue de nœuds clair : contrôle de flux, transformations, et **un** nœud
connexion configurable (plutôt qu’une entrée bibliothèque par type).

Pour **terminer** les modules déjà au catalogue et leur panneau d’édition
(Informatica-like / n8n-like), suivre FT-11 — cette fiche reste le contrat
catalogue + connecteurs.

## Périmètre / Non-objectifs

**In**

- Nœuds contrôle : if/else, switch, for-each, retry, wait, parallel, sub-pipeline
- Nœuds transform : map, filter, sort, aggregate, script…
- Nœud **Connexion** : choix du type + connection_id + mode lecture/écriture
- Sous-onglets config : connexion · lecture/écriture · mapping · paramètres
- Choix de colonnes ; mapping écriture ; truncate optionnel ; pre/post SQL
- Icônes par fonction / logo connecteur lié
- Règles de câblage : pas d’arête après un nœud écriture pure / avant lecture pure
  (retour 06) — à formaliser par ports

**Out**

- Marketplace plugins communautaires
- Tous les connecteurs cloud d’un coup (livrer par tranches)

## Concepts & modèle de données

- Manifest nœud : type, ports in/out, schema config JSON, icône
- Données tabulaires typées ; schéma amont visible dans l’UI
- Immutabilité schéma v0 : dérive détectée au test ≠ merge silencieux

## Contrats (API REST / gRPC / events UI)

- Catalogue servi au front (statique versionné ou endpoint)
- Engine : dispatch par `node.type`
- Validation graphe : API + client

## Règles métier & sécurité

- Identifiants SQL quotés / validés ; pas de concat unsafe
- Params pipeline injectés de façon liée (anti-injection)
- Connecteurs HTTP/BDD soumis aux règles SSRF/TLS (FT-09)
- Plugins WASM : même sandbox que scripts

## Critères d’acceptation

- [x] Un seul nœud « Connexion » en bibliothèque ; type choisi dans la config
- [x] Lecture avec sélection de colonnes
- [ ] Écriture avec mapping + option truncate *(mapping OK ; truncate / pre-post SQL hors slice — connecteurs SQL)*
- [x] Garde-fous de câblage avec toast explicite
- [ ] Au moins 1 connecteur SQL + 1 HTTP + fichiers locaux sandboxés en v0 *(fichiers locaux déjà couverts ailleurs ; SQL + HTTP hors de cette slice)*

## Notes slice v0 (FT-06 minimal)

- Kind unifié `connection` + `config.mode` = `read` | `write` ; source/cible legacy conservés hors palette.
- Runner API traite `connection` comme source (read) / target (write).
- Hors slice : connecteurs SQL / HTTP, truncate, pre/post SQL.

## Décisions ouvertes

- Liste exacte MVP des connecteurs (Postgres, HTTP, fichier en premier ?)
- Ports typés stricts vs any

## Références archive

- `archive/spec-integrateur-v2.md` §10–13
- `archive/retour_test_01.md`, `04.md`, `05.md`, `06.md`
- `archive/integrateur-engine/src/connectors*`
- `archive/integrateur-frontend/src/lib/editor/catalog.ts`
