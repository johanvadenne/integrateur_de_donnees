# BorderFlow — Vision produit

> Intégrateur de données : faire arriver les bonnes données au bon endroit,
> propres, à l’heure — et savoir quand ça casse.

## Problème

Les entreprises déplacent en permanence des données entre SaaS, bases, fichiers
et APIs. Les outils existants (n8n, Airbyte, Zapier, Make…) couvrent une partie
du besoin, mais peinent souvent à concilier **performance**, **isolation de
l’exécution**, **lisibilité des flux** et **contrôle opérationnel** (logs,
planification, versions).

Le vrai travail de l’utilisateur n’est pas « dessiner un graphe » : c’est
**obtenir un résultat fiable** et le superviser.

## Promesse

**BorderFlow** est une plateforme web d’intégration de données où l’on construit
des pipelines en nœuds, on les exécute de façon isolée, et on les opère
(planifications, exécutions, logs) depuis une même interface.

Promesse courte : *composer un flux, le lancer en confiance, comprendre ce
qui s’est passé*.

## Public

- Data engineers et développeurs back-end
- Équipes data / BI
- Utilisateurs métier à l’aise avec un mode visuel (sans forcément coder)

Contexte projet : développé en solo fullstack ; le rebuild privilégie la clarté
et les slices verticales plutôt qu’un monolithe de spec.

## Ce que BorderFlow est

- Un **studio** d’édition de pipelines (canvas node-based)
- Un **moteur d’exécution** sandboxé (WASM) pour isoler le code et les plugins
- Des **connecteurs** sources/destinations (BDD, HTTP, fichiers, cloud…)
- Une **couche ops** : exécutions, logs exploitables, planifications
- Une **hiérarchie** environnement → branche → projet → dossier
- Auth, admin d’environnement (droits absolus) et droits lecture/écriture par ressource
- Secrets gérés proprement (connexions)

## Ce que BorderFlow n’est pas (v0 / rebuild)

- Pas une app desktop (Tauri) pour l’instant — web d’abord
- Pas un ETL cloud managé type Fivetran (self-host / instance dédiée)
- Pas un orchestrateur batch généraliste type Airflow
- Pas une plateforme « intention → pipeline IA » dès le jour 1
  (piste stratégique plus tard, pas un engagement v0)

## Différenciateurs ciblés

1. **Exécution isolée** — runtime WASM, pas d’exécution opaque sur l’API
2. **Multi-langage sandboxé** — scripts utilisateur (JS / Python / …) dans le moteur
3. **Studio + ops dans le même produit** — construire et comprendre l’exécution
4. **Pipelines versionnés / publiables** — lancer un flux via API quand il est prêt
5. **Schémas assumés** — intégration plutôt immuable ; dérive de colonnes = signal,
   pas surprise silencieuse

## Principes produit (tirés des retours v2)

- Clarté visuelle avant densité : hiérarchie, icônes, tailles lisibles
- Un nœud « connexion » configurable plutôt qu’une explosion de types en bibliothèque
- Brouillons locaux explicites ; confirmation avant perte de travail
- Exécutions et logs navigables (pas seulement une liste plate)
- Planifications : types réutilisables, puis instances horaires
- Pas de suppression d’entités encore utilisées / publiées
- Mapping et choix de colonnes explicites à la lecture/écriture

## Architecture cible (rappel)

| Couche | Rôle |
|--------|------|
| Frontend web (SvelteKit) | Studio, admin, ops |
| API (Rust / Actix) | Auth, CRUD, orchestration |
| Moteur (Rust / Wasmtime + gRPC) | Exécution des pipelines |
| PostgreSQL + deploy (Docker) | Persistance et installation |

Détail technique : fiches sous [`docs/fiches/`](fiches/).

## Cap de rebuild

On reconstruit **depuis zéro**, en s’appuyant sur `archive/` comme mémoire
(leçons, retours, pièges sécurité/UX) — pas comme code à reporter tel quel.
Chaque capacité arrive par **slice** guidée par une fiche technique.
