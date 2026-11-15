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
- Nœuds **Source** et **Cible** distincts en palette (lecture vs écriture)
- Nœud **Connexion** unifié : compat graphes existants (hors palette, `legacy`)
- Sous-onglets config : connexion · champs / colonnes · mapping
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

- [x] Palette : modules **Source** et **Cible** distincts (Connexion hors palette)
- [x] Lecture avec sélection de colonnes
- [x] Écriture avec mapping + option truncate *(truncate SQL : FT-27/29 ; pre/post SQL hors v0)*
- [x] Garde-fous de câblage avec toast explicite
- [x] Au moins 1 connecteur SQL + 1 HTTP + fichiers locaux sandboxés en v0 *(SQL : FT-27/29 ; HTTP : FT-30)*

## Notes slice v0 (FT-06 minimal)

- Palette : `source` + `target` (accents / ports distincts).
- `connection` + `config.mode` = `read` | `write` : **legacy** (chargement / édition OK, plus proposé à l’ajout).
- Runner API traite `source` / `target` / `connection` (read|write).
- SQL livré : PostgreSQL (FT-27), MySQL + SQLite (FT-29) ; HTTP : FT-30 ; pre/post SQL hors v0.

## Décisions ouvertes

- Connecteurs suite : S3 (FT-32), OAuth2 HTTP (FT-33), webhook (FT-34),
  Oracle (FT-35) — catalogue §14
- Ports typés stricts vs any

## Références archive

- `archive/spec-integrateur-v2.md` §10–13
- `archive/retour_test_01.md`, `04.md`, `05.md`, `06.md`
- `archive/integrateur-engine/src/connectors*`
- `archive/integrateur-frontend/src/lib/editor/catalog.ts`
