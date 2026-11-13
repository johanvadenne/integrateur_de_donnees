# Intégrateur de Données — Tâches de développement détaillées

> **Version** : 2.1 — ajout de l'application desktop Tauri (Epic 27 + Epic 32)
> **Date** : 2 juillet 2026 (v2.0 : 30 mars 2026)
> **Référence** : spec-integrateur-v2.md
> **Contexte** : Développeur solo fullstack

---

## Légende

| Symbole | Signification |
|---------|---------------|
| 🔴 | Bloquant — aucune tâche dépendante ne peut démarrer sans |
| 🟠 | Haute priorité |
| 🟡 | Moyenne priorité |
| 🟢 | Basse priorité / amélioration |
| ⏱️ | Estimation en jours/homme |
| ⛓️ | Dépendances (tâches pré-requises) |

---

## Phase 1 — MVP

---

### Epic 1 : Initialisation et infrastructure

#### T-001 · Création des repositories GitHub
- Créer les 4 repos : `integrateur-api`, `integrateur-engine`, `integrateur-frontend`, `integrateur-deploy`
- README, LICENSE (AGPLv3 ou BSL), `.gitignore` pour chaque repo
- Configurer les branches (main, develop) et les protections
- 🔴 Bloquant | ⏱️ 0.5j

#### T-002 · Scaffolding backend (integrateur-api)
- Initialiser le Cargo workspace
- Structure : `src/` → routes, handlers, services, models, errors, middleware, config
- Fichier de configuration (`.env` / `config.toml`)
- Dépendances de base : actix-web, sqlx, serde, tracing, jsonwebtoken, argon2
- 🔴 Bloquant | ⛓️ T-001 | ⏱️ 1j

#### T-003 · Scaffolding moteur (integrateur-engine)
- Initialiser le projet Rust
- Structure : `src/` → grpc, runtime, nodes, connectors, plugins, config
- Dépendances de base : tonic (gRPC), wasmtime, serde
- 🔴 Bloquant | ⛓️ T-001 | ⏱️ 1j

#### T-004 · Scaffolding frontend (integrateur-frontend)
- Initialiser SvelteKit + Vite
- Installer et configurer Tailwind CSS
- Structure : routes, composants, stores, lib, i18n
- Configurer le client HTTP (fetch wrapper)
- 🔴 Bloquant | ⛓️ T-001 | ⏱️ 1j

#### T-005 · Dockerisation complète
- Dockerfile multi-stage pour l'API (Rust → slim runtime)
- Dockerfile multi-stage pour le moteur WASM (Rust → slim runtime)
- Dockerfile pour le frontend (build statique Svelte → Nginx)
- `docker-compose.yml` : nginx, frontend, api, engine, db (PostgreSQL)
- Volumes, réseaux internes, variables d'environnement
- 🔴 Bloquant | ⛓️ T-002, T-003, T-004 | ⏱️ 2.5j

#### T-006 · Configuration Nginx
- Reverse proxy : `/app/*` → frontend, `/api/*` → backend API
- Configuration TLS (Let's Encrypt ou auto-signé pour dev)
- Headers de sécurité (HSTS, CSP, X-Frame-Options, X-Content-Type-Options)
- Cache des assets statiques frontend
- ⛓️ T-005 | 🟠 Haute | ⏱️ 1j

#### T-007 · Configuration PostgreSQL et migrations
- Script d'initialisation de la base
- Installer et configurer sqlx-cli pour les migrations
- Configuration du pool de connexions (sqlx)
- Première migration : création du schéma de base
- Seed de données de test (utilisateur admin)
- 🔴 Bloquant | ⛓️ T-005 | ⏱️ 1.5j

#### T-008 · Pipeline CI/CD (GitHub Actions)
- Workflow API : cargo check, clippy, rustfmt, cargo test, Docker build+push
- Workflow Engine : idem
- Workflow Frontend : eslint, prettier, vitest, Docker build+push
- Déclenchement sur push/PR vers main et develop
- ⛓️ T-002, T-003, T-004 | 🟠 Haute | ⏱️ 2j

#### T-009 · Définitions gRPC (.proto)
- Définir le service `EngineService` : `ExecutePipeline`, `DebugPipeline`, `CompilePipeline`, `HealthCheck`, `CancelExecution`
- Définir les messages : `ExecuteRequest`, `ExecutionEvent`, `DebugCommand`, `DebugEvent`, `CompileRequest`, `CompileResponse`
- Configurer la génération de code Rust (tonic-build) côté API et Engine
- Mécanisme de partage des .proto entre repos (sous-module Git ou copie dans CI)
- 🔴 Bloquant | ⛓️ T-002, T-003 | ⏱️ 2j

---

### Epic 2 : Backend — Structure de base (Actix Web)

#### T-010 · Configuration et middleware
- Chargement de la config depuis .env et config.toml
- Middleware de logging (tracing + tracing-actix-web)
- Middleware CORS (configurable par environnement)
- Health check : `GET /api/health`
- 🔴 Bloquant | ⛓️ T-002 | ⏱️ 1.5j

#### T-011 · Gestion d'erreurs globale
- Type d'erreur applicatif unifié (`AppError` avec enum de variants)
- Mapping automatique vers les codes HTTP
- Réponses JSON structurées : `{ "error": "...", "message": "...", "details": {...} }`
- Support i18n des messages d'erreur
- ⛓️ T-010 | 🟠 Haute | ⏱️ 1j

#### T-012 · Couche repository (accès BDD)
- Trait `Repository<T>` générique (CRUD)
- Implémentation avec sqlx (requêtes préparées, transactions)
- Helpers pour la pagination, le filtrage et le tri
- Tests d'intégration avec base de test éphémère
- 🔴 Bloquant | ⛓️ T-007, T-010 | ⏱️ 2j

---

### Epic 3 : Organisations, workspaces et projets

#### T-013 · Modèle et migrations — organisations
- Table `organizations` : id, name, slug, owner_id, created_at, updated_at
- Table `user_organizations` : user_id, organization_id, role (owner/admin/member), joined_at
- Migration
- 🔴 Bloquant | ⛓️ T-012 | ⏱️ 1j

#### T-014 · API organisations
- `POST /api/organizations` — créer
- `GET /api/organizations` — lister (mes organisations)
- `GET /api/organizations/:id` — détail
- `PUT /api/organizations/:id` — modifier
- `DELETE /api/organizations/:id` — supprimer (owner uniquement)
- `POST /api/organizations/:id/members` — inviter un membre
- `PUT /api/organizations/:id/members/:user_id` — changer le rôle
- `DELETE /api/organizations/:id/members/:user_id` — retirer un membre
- ⛓️ T-013, T-022 | 🟠 Haute | ⏱️ 2.5j

#### T-015 · Modèle et migrations — workspaces
- Table `workspaces` : id, name, slug, organization_id, created_at, updated_at
- Table `user_workspaces` : user_id, workspace_id, role (admin/editor/viewer), joined_at
- Migration
- 🔴 Bloquant | ⛓️ T-013 | ⏱️ 1j

#### T-016 · API workspaces
- `POST /api/organizations/:id/workspaces` — créer
- `GET /api/organizations/:id/workspaces` — lister
- `GET /api/workspaces/:id` — détail
- `PUT /api/workspaces/:id` — modifier
- `DELETE /api/workspaces/:id` — supprimer
- Gestion des membres du workspace
- ⛓️ T-015, T-022 | 🟠 Haute | ⏱️ 2j

#### T-017 · Modèle et migrations — projets
- Table `projects` : id, name, description, workspace_id, tags (jsonb), created_at, updated_at
- Migration
- 🔴 Bloquant | ⛓️ T-015 | ⏱️ 0.5j

#### T-018 · API projets
- CRUD complet pour les projets
- Filtrage par workspace, recherche par nom, tri par date
- Gestion des tags
- ⛓️ T-017, T-022 | 🟠 Haute | ⏱️ 1.5j

---

### Epic 4 : Authentification et gestion des utilisateurs

#### T-019 · Modèle utilisateur et migrations
- Table `users` : id, email, password_hash (nullable pour OAuth), display_name, avatar_url, locale (fr/en), created_at, updated_at
- Table `oauth_accounts` : id, user_id, provider (google/github/microsoft), provider_user_id, access_token, refresh_token, created_at
- Table `sessions` : id, user_id, refresh_token_hash, expires_at, ip, user_agent, created_at
- Table `login_logs` : id, user_id, ip, user_agent, status (success/failure), provider, created_at
- Migration
- 🔴 Bloquant | ⛓️ T-012 | ⏱️ 1.5j

#### T-020 · Inscription et connexion (email + password)
- `POST /api/auth/register` — inscription avec validation (email, mot de passe fort)
- Hachage argon2
- `POST /api/auth/login` — connexion, génération JWT + refresh token
- `POST /api/auth/refresh` — rafraîchissement du token
- `POST /api/auth/logout` — révocation du refresh token
- Enregistrement dans `login_logs` à chaque tentative
- ⛓️ T-019 | 🟠 Haute | ⏱️ 2.5j

#### T-021 · OAuth2 — Google, GitHub, Microsoft
- Configuration des clients OAuth2 (redirect URI, scopes)
- `POST /api/auth/login/google` — flow OAuth2 Google
- `POST /api/auth/login/github` — flow OAuth2 GitHub
- `POST /api/auth/login/microsoft` — flow OAuth2 Microsoft
- Création automatique du compte si première connexion
- Liaison avec un compte existant si même email
- ⛓️ T-019 | 🟠 Haute | ⏱️ 3j

#### T-022 · Middleware d'authentification et autorisation
- Extraction et validation du JWT depuis le header `Authorization: Bearer ...`
- Injection de l'utilisateur courant dans le contexte de requête
- Guard de rôle au niveau organisation (`OrgRole::Admin`)
- Guard de rôle au niveau workspace (`WsRole::Editor`)
- Guard de permission au niveau template
- 🔴 Bloquant | ⛓️ T-020 | ⏱️ 2j

#### T-023 · Endpoints utilisateur
- `GET /api/users/me` — profil courant
- `PUT /api/users/me` — mise à jour (nom, avatar, locale)
- `PUT /api/users/me/password` — changement de mot de passe
- `GET /api/users/me/sessions` — sessions actives
- `DELETE /api/users/me/sessions/:id` — révoquer une session
- ⛓️ T-022 | 🟡 Moyenne | ⏱️ 1.5j

---

### Epic 5 : Connexions aux sources de données

#### T-024 · Modèle et migrations — connexions
- Table `connections` : id, workspace_id, name, connector_type, config (jsonb), credentials_encrypted (bytea), capabilities (read/write/both), created_by, created_at, updated_at
- Chiffrement AES-256 des credentials avant insertion
- Migration
- 🔴 Bloquant | ⛓️ T-015 | ⏱️ 1.5j

#### T-025 · API connexions
- `POST /api/workspaces/:id/connections` — créer (admin workspace)
- `GET /api/workspaces/:id/connections` — lister (sans secrets)
- `GET /api/workspaces/:id/connections/:id` — détail
- `PUT /api/workspaces/:id/connections/:id` — modifier
- `DELETE /api/workspaces/:id/connections/:id` — supprimer
- `POST /api/workspaces/:id/connections/:id/test` — tester la connexion
- ⛓️ T-024, T-022 | 🟠 Haute | ⏱️ 2j

---

### Epic 6 : Templates — CRUD et versionnement

#### T-026 · Modèle et migrations — templates
- Table `templates` : id, name, description, project_id, owner_id, current_version, tags (jsonb), created_at, updated_at, deleted_at (soft delete)
- Table `template_versions` : id, template_id, version_number, schema_version, content (jsonb), commit_message, author_id, hash_sha256, created_at
- Table `template_permissions` : template_id, user_id, permission (owner/editor/viewer)
- Index sur template_id + version_number (unique)
- Migration
- 🔴 Bloquant | ⛓️ T-017 | ⏱️ 1.5j

#### T-027 · CRUD templates
- `POST /api/projects/:id/templates` — créer un template vide
- `GET /api/projects/:id/templates` — lister (pagination, filtres, recherche, tags)
- `GET /api/templates/:id` — récupérer (dernière version)
- `PUT /api/templates/:id` — modifier les métadonnées
- `DELETE /api/templates/:id` — soft delete
- Vérification des permissions à chaque opération
- 🔴 Bloquant | ⛓️ T-026, T-022 | ⏱️ 2.5j

#### T-028 · Sauvegarde et versionnement
- `POST /api/templates/:id/versions` — sauvegarder une nouvelle version
- Payload : contenu jsonb + message de commit optionnel
- Calcul automatique du hash SHA-256
- Incrémentation automatique du numéro de version
- ⛓️ T-027 | 🔴 Bloquant | ⏱️ 2j

#### T-029 · Historique et rollback
- `GET /api/templates/:id/versions` — lister toutes les versions (pagination)
- `GET /api/templates/:id/versions/:version` — récupérer une version spécifique
- `POST /api/templates/:id/rollback/:version` — restaurer (crée une nouvelle version)
- ⛓️ T-028 | 🟠 Haute | ⏱️ 1.5j

#### T-030 · Export / Import JSON
- `GET /api/templates/:id/export` — export JSON complet (template + métadonnées)
- `POST /api/projects/:id/templates/import` — import depuis fichier JSON
- Validation du schéma JSON à l'import
- ⛓️ T-027 | 🟡 Moyenne | ⏱️ 1.5j

#### T-031 · Permissions par template
- `GET /api/templates/:id/permissions` — lister les permissions
- `POST /api/templates/:id/permissions` — ajouter un utilisateur
- `PUT /api/templates/:id/permissions/:user_id` — modifier
- `DELETE /api/templates/:id/permissions/:user_id` — retirer
- ⛓️ T-027 | 🟡 Moyenne | ⏱️ 1.5j

---

### Epic 7 : Paramètres configurables hiérarchiques

#### T-032 · Modèle et migrations — settings
- Table `settings_instance` : key, value (jsonb)
- Table `settings_workspace` : workspace_id, key, value (jsonb)
- Table `settings_project` : project_id, key, value (jsonb)
- Table `settings_pipeline` : template_id, key, value (jsonb)
- Clés prédéfinies : max_memory_mb, max_execution_time_s, default_log_verbosity, default_on_error, default_retry_count, default_retry_delay_ms, default_batch_size, default_parallel_branches, checkpoint_enabled, data_preview_max_rows
- Valeurs par défaut pour le niveau instance
- Migration + seed des defaults
- 🔴 Bloquant | ⛓️ T-012 | ⏱️ 1.5j

#### T-033 · API settings et résolution hiérarchique
- `GET /api/settings/instance` — paramètres globaux
- `PUT /api/settings/instance` — modifier (admin)
- `GET /api/workspaces/:id/settings` — paramètres effectifs (hérités + surchargés)
- `PUT /api/workspaces/:id/settings` — surcharger pour ce workspace
- Idem pour project et pipeline
- Fonction de résolution : nœud → pipeline → projet → workspace → instance
- ⛓️ T-032, T-022 | 🟠 Haute | ⏱️ 2.5j

---

### Epic 8 : Moteur d'exécution WASM

#### T-034 · Serveur gRPC du moteur
- Implémenter le serveur gRPC avec tonic
- Service `EngineService` : health check, stubs pour les autres méthodes
- Configuration : port, limites, logging
- Tests de connexion API → Engine
- 🔴 Bloquant | ⛓️ T-003, T-009 | ⏱️ 2j

#### T-035 · Client gRPC côté API
- Client tonic dans le backend API
- Connection pool vers le moteur
- Retry automatique en cas de déconnexion
- Wrapping des appels gRPC dans des services API
- 🔴 Bloquant | ⛓️ T-009, T-010 | ⏱️ 1.5j

#### T-036 · Runtime Wasmtime — initialisation
- Configuration de Wasmtime : Engine, Store, Linker
- Configuration WASI : capabilities minimales
- Configuration des limites : mémoire, fuel (CPU timeout)
- Résolution des paramètres via la hiérarchie de config
- 🔴 Bloquant | ⛓️ T-034 | ⏱️ 2.5j

#### T-037 · Compilation JIT (mode dev)
- Traduction du template JSON en représentation intermédiaire (graphe de nœuds)
- Génération et compilation WASM à la volée
- Exécution immédiate avec retour des résultats
- Gestion des erreurs (timeout, OOM, panic dans le WASM)
- 🔴 Bloquant | ⛓️ T-036 | ⏱️ 5j

#### T-038 · Compilation AOT (mode prod)
- Compilation avec optimisations Cranelift
- Sérialisation du module compilé sur disque
- Chargement du module précompilé pour exécution rapide
- Invalidation du cache lors de mise à jour du template
- ⛓️ T-037 | 🟠 Haute | ⏱️ 3j

#### T-039 · Stockage des artefacts compilés
- Table `compiled_artifacts` : id, template_id, version_id, file_path, hash_sha256, compiled_at, compiler_version
- Sauvegarde sur disque (`/data/artifacts/`)
- API : `GET /api/templates/:id/artifacts` — lister les compilations
- Nettoyage des anciens artefacts (politique de rétention)
- ⛓️ T-038, T-028 | 🟡 Moyenne | ⏱️ 1.5j

#### T-040 · Sandbox et isolation
- Vérification de l'isolation WASI (pas d'accès FS/réseau non autorisé)
- Tests de sécurité : tentative d'accès FS, réseau, mémoire excessive
- Logging des métriques d'exécution (durée, mémoire peak, fuel consommé)
- ⛓️ T-036 | 🟠 Haute | ⏱️ 2j

#### T-041 · Orchestrateur de pipeline dans le moteur
- Parser le template JSON et construire le graphe d'exécution (DAG)
- Détection des branches parallèles
- Exécution séquentielle ou parallèle selon le graphe
- Gestion du transit de données entre nœuds (streaming et batch)
- Support des boucles (ForEach) et branchements (If/Else, Switch)
- 🔴 Bloquant | ⛓️ T-037 | ⏱️ 5j

#### T-042 · API d'exécution de pipeline
- `POST /api/templates/:id/execute` — soumettre une exécution (async)
- Retourne un `execution_id` immédiatement
- `GET /api/executions/:id` — statut de l'exécution
- `GET /api/executions/:id/logs` — logs (polling)
- `POST /api/executions/:id/cancel` — annuler
- File d'attente des exécutions (PostgreSQL-backed job queue)
- ⛓️ T-035, T-041, T-027 | 🔴 Bloquant | ⏱️ 3j

---

### Epic 9 : Nœuds de contrôle de flux

#### T-043 · Nœud If / Else
- Évalue une condition (expression ou script) sur les données entrantes
- Deux ports de sortie : `true` et `false`
- Support des opérateurs de comparaison, logiques, et regex
- ⛓️ T-041 | 🟠 Haute | ⏱️ 2j

#### T-044 · Nœud Switch / Case
- Évalue une valeur contre N cas définis
- N ports de sortie + port `default`
- Support des comparaisons strictes, regex, ranges
- ⛓️ T-041 | 🟠 Haute | ⏱️ 2j

#### T-045 · Nœud For Each
- Itère sur une liste/tableau d'éléments
- Exécute un sous-graphe pour chaque élément
- Collecte des résultats en sortie
- Paramètre de parallélisme (1 = séquentiel, N = parallèle)
- ⛓️ T-041 | 🟠 Haute | ⏱️ 3j

#### T-046 · Nœud Retry
- Réexécute un nœud en cas d'échec
- Config : max_attempts, delay_ms, backoff_multiplier
- Conditions de retry configurables (codes d'erreur spécifiques)
- ⛓️ T-041 | 🟠 Haute | ⏱️ 1.5j

#### T-047 · Nœud Wait / Delay
- Pause d'une durée fixe ou dynamique (expression)
- Ne bloque pas les autres branches parallèles
- ⛓️ T-041 | 🟡 Moyenne | ⏱️ 0.5j

#### T-048 · Nœud Sub-pipeline (sous-flux)
- Référence un autre template par ID
- Passage de paramètres en entrée (mapping des variables)
- Récupération des résultats en sortie
- Protection contre la récursion infinie (profondeur max configurable)
- ⛓️ T-041, T-027 | 🟠 Haute | ⏱️ 3j

#### T-049 · Exécution parallèle de branches
- Détection automatique des branches indépendantes dans le DAG
- Exécution concurrente (tokio tasks)
- Nœud de synchronisation implicite (attend la fin de toutes les branches)
- Paramètre `max_parallel_branches` (depuis la config hiérarchique)
- ⛓️ T-041 | 🟠 Haute | ⏱️ 3j

---

### Epic 10 : Nœuds de transformation

#### T-050 · Nœud Filter
- Filtrage de lignes selon une condition (expression ou script)
- Config : champ, opérateur, valeur (mode simple) ou expression libre (mode avancé)
- ⛓️ T-041 | 🟠 Haute | ⏱️ 1.5j

#### T-051 · Nœud Map / Transform
- Transformation de chaque ligne : renommage, calculs, formatage
- Mode expression simple + mode script (JS/Python)
- ⛓️ T-041, T-060 | 🟠 Haute | ⏱️ 2j

#### T-052 · Nœud Merge / Join
- Fusion de deux entrées : inner join, left join, outer join, union
- Config : clé de jointure, type de jointure
- ⛓️ T-041 | 🟡 Moyenne | ⏱️ 2j

#### T-053 · Nœud Aggregate
- Agrégation : count, sum, avg, min, max, group by
- Config : champs de groupement, fonctions d'agrégation
- ⛓️ T-041 | 🟡 Moyenne | ⏱️ 2j

#### T-054 · Nœud Sort
- Tri par un ou plusieurs champs (asc/desc)
- ⛓️ T-041 | 🟢 Basse | ⏱️ 0.5j

#### T-055 · Nœud Deduplicate
- Suppression des doublons sur une ou plusieurs clés
- Config : stratégie (garder le premier, le dernier)
- ⛓️ T-041 | 🟢 Basse | ⏱️ 0.5j

---

### Epic 11 : Scripting utilisateur (JS + Python)

#### T-056 · Intégration QuickJS pour JavaScript
- Compilation de QuickJS en WASM ou intégration via binding Rust
- Nœud `script/javascript` dans le moteur
- Injection des données d'entrée dans le contexte JS (variable `input`)
- Récupération de la valeur de retour comme données de sortie
- Gestion des erreurs JS (syntax error, runtime error)
- Timeout d'exécution du script
- ⛓️ T-037 | 🟠 Haute | ⏱️ 4j

#### T-057 · Intégration RustPython pour Python
- Intégration de RustPython dans le moteur
- Nœud `script/python`
- Injection/extraction des données (conversion Rust ↔ Python)
- Support des modules de base : json, re, math, datetime, collections
- ⛓️ T-037 | 🟠 Haute | ⏱️ 4j

---

### Epic 12 : Parsers de données natifs

#### T-058 · Parsers JSON + CSV
- Parser JSON : serde_json, nœud `parser/json` (parse, stringify, JSONPath)
- Parser CSV : crate csv, nœud `parser/csv` (délimiteur, en-têtes, encodage)
- ⛓️ T-041 | 🟠 Haute | ⏱️ 2j

#### T-059 · Parsers XML + HTML
- Parser XML : quick-xml, nœud `parser/xml` (XPath)
- Parser HTML : scraper, nœud `parser/html` (sélecteurs CSS)
- ⛓️ T-041 | 🟡 Moyenne | ⏱️ 2j

#### T-060 · Parsers YAML + TOML + Excel
- Parser YAML : serde_yaml, nœud `parser/yaml`
- Parser TOML : toml, nœud `parser/toml`
- Parser Excel : calamine (lecture) + rust_xlsxwriter (écriture), nœud `parser/excel`
- Support multi-feuilles et types de données pour Excel
- ⛓️ T-041 | 🟠 Haute | ⏱️ 2.5j

---

### Epic 13 : Connecteurs MVP

#### T-061 · Trait Connector et architecture plugin
- Définition du trait `Connector` : `connect()`, `read()`, `write()`, `schema()`
- Types communs : `DataRow`, `DataSchema`, `DataStream`, `ConnectorConfig`
- Registry de connecteurs (connecteurs natifs + plugins)
- Support du mode streaming et batch par connecteur
- 🔴 Bloquant | ⛓️ T-041 | ⏱️ 2.5j

#### T-062 · Connecteur API REST
- Config : URL, méthode, headers, auth (API key, Bearer, Basic, OAuth2)
- Pagination automatique (offset, cursor, link header)
- Transformation réponse JSON → DataRow
- Rate limiting (retry avec backoff exponentiel)
- ⛓️ T-061 | 🟠 Haute | ⏱️ 3j

#### T-063 · Connecteur PostgreSQL
- Config : host, port, database, user, password, SSL
- Lecture : requête SQL libre ou sélection de table avec filtres
- Écriture : insert, upsert, update (gestion des conflits)
- Introspection du schéma (tables, colonnes, types)
- Mode streaming via curseurs
- ⛓️ T-061 | 🟠 Haute | ⏱️ 3j

#### T-064 · Connecteur MySQL
- Même interface que PostgreSQL, adaptée à MySQL
- Utilisation du driver mysql_async
- ⛓️ T-061 | 🟡 Moyenne | ⏱️ 2j

#### T-065 · Connecteur MongoDB
- Connexion via le driver officiel Rust (mongodb)
- Lecture : find, aggregate pipeline
- Écriture : insert, update, upsert
- Introspection des collections
- ⛓️ T-061 | 🟡 Moyenne | ⏱️ 2.5j

#### T-066 · Connecteur SQLite
- Lecture/écriture via rusqlite
- Adapté aux fichiers de base de données uploadés
- ⛓️ T-061 | 🟢 Basse | ⏱️ 1j

#### T-067 · Connecteur fichiers (CSV / Excel / JSON / XML)
- Lecture depuis le système de fichiers local ou fichier uploadé
- Écriture vers fichier téléchargeable
- Réutilisation des parsers T-058, T-059, T-060
- ⛓️ T-061, T-058, T-059, T-060 | 🟠 Haute | ⏱️ 2j

---

### Epic 14 : Système de plugins WASM

#### T-068 · Format de plugin et validation
- Définir le format de plugin : manifest.json + plugin.wasm + icon.svg + README.md + config-schema.json
- Validation du manifest (champs requis, interface déclarée, version)
- Validation du module WASM (imports/exports conformes à l'interface)
- ⛓️ T-036 | 🟠 Haute | ⏱️ 2j

#### T-069 · Registry de plugins
- Table `plugins` : id, workspace_id, name, version, type (connector/transformer), manifest (jsonb), wasm_path, icon_path, installed_by, created_at
- `POST /api/workspaces/:id/plugins` — installer (upload .wasm + manifest)
- `GET /api/workspaces/:id/plugins` — lister les plugins installés
- `DELETE /api/workspaces/:id/plugins/:id` — désinstaller
- ⛓️ T-068, T-025 | 🟠 Haute | ⏱️ 2.5j

#### T-070 · Chargement et exécution de plugins
- Chargement dynamique du module WASM plugin dans Wasmtime
- Exécution dans la même sandbox que les templates natifs
- Interface Connector pour les plugins de type connector
- Interface Transformer pour les plugins de type transformer
- ⛓️ T-069, T-061 | 🟠 Haute | ⏱️ 3j

---

### Epic 15 : Gestion des erreurs et checkpointing

#### T-071 · Gestion d'erreur configurable par nœud
- Lecture du paramètre `on_error` (stop/continue) depuis la config du nœud
- Résolution hiérarchique si non défini au niveau nœud
- Lecture du paramètre `log_verbosity` par nœud
- Logging conditionnel selon la verbosité
- ⛓️ T-041, T-033 | 🟠 Haute | ⏱️ 1.5j

#### T-072 · Checkpointing
- Sauvegarde d'un checkpoint après chaque nœud terminé avec succès
- Table `checkpoints` : id, execution_id, node_id, state (jsonb), data_path (pour gros volumes sur disque), created_at
- Détection du dernier checkpoint valide lors d'une reprise
- ⛓️ T-041, T-042 | 🟠 Haute | ⏱️ 3j

#### T-073 · Reprise d'exécution
- `POST /api/executions/:id/resume` — reprendre depuis le dernier checkpoint
- Reconstruction de l'état du pipeline à partir du checkpoint
- Reprise de l'exécution au nœud suivant
- ⛓️ T-072 | 🟠 Haute | ⏱️ 2j

---

### Epic 16 : Triggers et déclencheurs

#### T-074 · Trigger CRON
- Table `schedules` : id, template_id, cron_expression, enabled, last_run, next_run, created_at
- Service de planification dans l'API (tokio-cron-scheduler)
- Déclenchement automatique via appel gRPC au moteur
- ⛓️ T-042 | 🟠 Haute | ⏱️ 2.5j

#### T-075 · Trigger Webhook entrant
- Table `webhooks` : id, template_id, path (unique), secret_hash, enabled, created_at
- Endpoint dynamique : `POST /api/hooks/:path`
- Validation du secret (HMAC)
- Le body du webhook est injecté comme données d'entrée du pipeline
- ⛓️ T-042 | 🟠 Haute | ⏱️ 2j

#### T-076 · Trigger File Watcher
- Service de surveillance de dossiers (notify crate en Rust)
- Config : chemin, pattern (glob), intervalle de polling
- Déclenchement du pipeline quand un nouveau fichier correspond au pattern
- Le chemin du fichier est injecté comme variable d'entrée
- ⛓️ T-042 | 🟡 Moyenne | ⏱️ 2j

#### T-077 · Trigger BDD (PostgreSQL LISTEN/NOTIFY)
- Écoute des notifications PostgreSQL sur un canal configurable
- Déclenchement du pipeline à la réception d'une notification
- Le payload de la notification est injecté comme données d'entrée
- ⛓️ T-042 | 🟡 Moyenne | ⏱️ 2j

#### T-078 · API et configuration des triggers
- `POST /api/templates/:id/triggers` — ajouter un trigger
- `GET /api/templates/:id/triggers` — lister
- `PUT /api/templates/:id/triggers/:id` — modifier
- `DELETE /api/templates/:id/triggers/:id` — supprimer
- `PUT /api/templates/:id/triggers/:id/toggle` — activer/désactiver
- ⛓️ T-074, T-075, T-076, T-077 | 🟠 Haute | ⏱️ 1.5j

---

### Epic 17 : Variables d'environnement

#### T-079 · Résolution des variables dans les templates
- Parser la syntaxe `{{env.NOM}}`, `{{var.nom}}`, `{{sys.nom}}`
- Résolution des `env` depuis les variables d'environnement du serveur
- Résolution des `var` depuis les variables définies dans le template (avec defaults)
- Résolution des `sys` : `current_date`, `current_timestamp`, `workspace_id`, `template_id`, `execution_id`
- Injection des valeurs résolues dans la config des nœuds avant exécution
- ⛓️ T-041 | 🟠 Haute | ⏱️ 2j

#### T-080 · Variables de template (overrides à l'exécution)
- Les variables de template sont définies dans le JSON du template (section `variables`)
- `POST /api/templates/:id/execute` accepte un body `{ "variables": { "key": "value" } }` pour surcharger les defaults
- Validation des types des variables
- ⛓️ T-079, T-042 | 🟡 Moyenne | ⏱️ 1j

---

### Epic 18 : Frontend — Pages et navigation

#### T-081 · Système i18n
- Fichiers de traduction JSON : `fr.json`, `en.json`
- Store Svelte pour la langue courante
- Fonction `t('key')` pour les traductions
- Fallback anglais si clé manquante
- Sélecteur de langue dans les préférences
- 🔴 Bloquant | ⛓️ T-004 | ⏱️ 2j

#### T-082 · Page Login / Register
- Formulaire de connexion (email + password)
- Formulaire d'inscription
- Boutons OAuth2 (Google, GitHub, Microsoft)
- Gestion du JWT (stockage, refresh automatique)
- Redirection post-login
- ⛓️ T-004, T-081 | 🟠 Haute | ⏱️ 2.5j

#### T-083 · Layout principal et navigation
- Sidebar : menu principal (Dashboard, Projets, Statistiques, Connexions, Plugins, Paramètres)
- Header : sélecteur d'organisation/workspace, profil utilisateur, notifications
- Breadcrumb contextuel
- Design minimaliste Linear/Vercel
- ⛓️ T-004, T-081 | 🟠 Haute | ⏱️ 2.5j

#### T-084 · Page Dashboard (accueil)
- Résumé : dernières exécutions (liste rapide), pipelines actifs, alertes récentes
- Accès rapide aux projets et templates récents
- ⛓️ T-083, T-042 | 🟡 Moyenne | ⏱️ 2j

#### T-085 · Pages Organisations et Workspaces
- Liste des organisations de l'utilisateur
- Gestion des membres (inviter, changer rôle, retirer)
- Liste des workspaces dans une organisation
- Création/modification/suppression
- ⛓️ T-083, T-014, T-016 | 🟡 Moyenne | ⏱️ 2.5j

#### T-086 · Page Projets et Templates
- Liste des projets dans un workspace (grille ou liste)
- Dans un projet : liste des templates
- Recherche, filtrage par tag, tri
- Actions : créer, dupliquer, supprimer, exporter
- Indicateurs : dernière modif, dernier run, statut, prochain run planifié
- ⛓️ T-083, T-018, T-027 | 🟠 Haute | ⏱️ 3j

---

### Epic 19 : Frontend — Éditeur visuel (Rete.js)

#### T-087 · Intégration Rete.js v2 dans Svelte
- Installation et configuration de Rete.js v2
- Svelte render plugin pour le rendu des nœuds
- Canvas avec zoom (molette), pan (clic droit drag), minimap
- Système de connexions entre ports
- ⛓️ T-004 | 🔴 Bloquant | ⏱️ 4j

#### T-088 · Bibliothèque de nœuds — Panel latéral gauche
- Panel catégorisé : Connecteurs, Transformateurs, Contrôle, Scripts, Parsers, Plugins
- Icônes et couleurs distinctives par catégorie
- Recherche dans le panel
- Glisser-déposer vers le canvas
- ⛓️ T-087 | 🟠 Haute | ⏱️ 2.5j

#### T-089 · Panel de propriétés — Panel latéral droit
- Affichage au clic sur un nœud sélectionné
- Formulaire dynamique selon le type de nœud
- Champs : inputs, selects, textarea, code editor, toggles
- Validation en temps réel
- Section erreur : `on_error` et `log_verbosity`
- Support des variables `{{...}}` dans les champs texte
- ⛓️ T-087 | 🟠 Haute | ⏱️ 3j

#### T-090 · Éditeur de code intégré (CodeMirror)
- Intégration CodeMirror 6 dans Svelte
- Coloration syntaxique : JavaScript, Python
- Autocomplétion basique (mots-clés + API `input`)
- Affichage inline des erreurs de syntaxe
- Utilisé dans les nœuds script et les conditions avancées
- ⛓️ T-087 | 🟡 Moyenne | ⏱️ 3j

#### T-091 · Sérialisation canvas ↔ JSON
- Export de l'état du canvas vers le format JSON du template (nœuds, edges, positions, config)
- Import d'un template JSON et reconstruction complète du canvas
- Auto-save périodique (debounced)
- Synchronisation avec l'API de sauvegarde (T-028)
- ⛓️ T-087, T-028 | 🔴 Bloquant | ⏱️ 2.5j

#### T-092 · Barre d'outils de l'éditeur
- Boutons : Sauvegarder, Run (dev), Run Prod, Debug, Annuler
- Sélecteur de version (dropdown avec historique)
- Input de message de commit (popup à la sauvegarde)
- Bouton Export JSON
- Indicateur de statut (sauvegardé / non sauvegardé)
- ⛓️ T-087 | 🟠 Haute | ⏱️ 1.5j

#### T-093 · Exécution depuis l'éditeur
- Bouton "Run" → appel API `POST /api/templates/:id/execute`
- Polling du statut et des logs
- Mise en surbrillance du nœud en cours d'exécution sur le canvas
- Console de logs intégrée en bas de l'éditeur
- ⛓️ T-091, T-042 | 🟠 Haute | ⏱️ 3j

#### T-094 · Data preview par nœud
- Au clic sur un nœud exécuté : affichage des données de sortie
- Tableau paginé avec colonnes auto-détectées
- Aperçu du schéma (colonnes, types)
- Indicateur de volume (nombre de lignes)
- ⛓️ T-093 | 🟡 Moyenne | ⏱️ 2.5j

---

### Epic 20 : Mode debug pas-à-pas

#### T-095 · Implémentation gRPC DebugPipeline
- Flux bi-directionnel : DebugCommand (continue, step, stop) ↔ DebugEvent (breakpoint_hit, data_available)
- Le moteur pause l'exécution aux nœuds marqués comme breakpoint
- Envoi des données d'entrée/sortie du nœud à chaque pause
- ⛓️ T-041, T-034 | 🟠 Haute | ⏱️ 3j

#### T-096 · UI debug dans l'éditeur
- Clic droit sur un nœud → "Ajouter/Retirer breakpoint" (indicateur visuel rouge)
- Bouton "Debug" dans la barre d'outils
- Contrôles : Play (continue), Step (nœud suivant), Stop
- Mise en surbrillance du nœud en pause
- Panel d'inspection : données d'entrée et de sortie du nœud courant
- Panel "Watch" : variables surveillées
- ⛓️ T-095, T-087 | 🟠 Haute | ⏱️ 3j

---

### Epic 21 : Logs d'exécution et audit

#### T-097 · Logs d'exécution sur disque
- Écriture des logs au format JSON lines dans `/data/logs/{execution_id}.jsonl`
- Rotation et compression configurables
- Rétention configurable (par workspace et par instance)
- ⛓️ T-041 | 🟠 Haute | ⏱️ 1.5j

#### T-098 · Table et API des exécutions
- Table `executions` : id, template_id, version_id, user_id, trigger_type, status (queued/running/success/error/cancelled), started_at, finished_at, duration_ms, rows_processed, bytes_processed, error_message, log_file_path
- `GET /api/templates/:id/executions` — historique paginé
- `GET /api/executions/:id` — détail
- `GET /api/executions/:id/logs` — contenu du fichier de log (paginé)
- ⛓️ T-042 | 🟠 Haute | ⏱️ 2j

#### T-099 · Audit trail
- Table `audit_log` : id, user_id, action (enum), resource_type, resource_id, details (jsonb), ip, created_at
- Actions : create, update, delete, execute, login, logout, invite_member, change_role, etc.
- Insertion automatique via middleware ou helpers dans les handlers
- `GET /api/workspaces/:id/audit` — consultation (admin)
- Export CSV/JSON
- ⛓️ T-012, T-022 | 🟠 Haute | ⏱️ 2.5j

#### T-100 · Page historique des exécutions (frontend)
- Liste des exécutions par template (tableau paginé)
- Filtres : statut, date, trigger
- Détail d'une exécution : logs complets, métriques, checkpoints
- ⛓️ T-098, T-083 | 🟡 Moyenne | ⏱️ 2.5j

---

### Epic 22 : Dashboard de statistiques

#### T-101 · API de statistiques
- `GET /api/workspaces/:id/stats/executions` — exécutions par période (jour/semaine/mois)
- `GET /api/workspaces/:id/stats/success-rate` — taux succès/échec
- `GET /api/workspaces/:id/stats/duration` — durée moyenne (min/max/avg)
- `GET /api/workspaces/:id/stats/volume` — volume traité (lignes, octets)
- `GET /api/workspaces/:id/stats/top-pipelines` — top pipelines exécutés
- `GET /api/workspaces/:id/stats/top-errors` — erreurs les plus fréquentes
- `GET /api/workspaces/:id/stats/node-performance` — temps par nœud
- Paramètres : period (7d, 30d, 90d, custom), project_id, template_id
- Table `stats_executions` pour les données agrégées (job de calcul périodique)
- ⛓️ T-098, T-012 | 🟠 Haute | ⏱️ 3j

#### T-102 · Page Statistiques (frontend)
- Page dédiée dans le menu principal
- Widgets de graphiques configurables (Chart.js ou similar via Svelte)
- Graphiques : barres, courbes, donuts, heatmap, barres horizontales
- Chaque widget : sélecteur de période, filtres, type de graphique
- Layout drag-and-drop pour réorganiser les widgets
- Sauvegarde de la disposition par utilisateur
- ⛓️ T-101, T-083 | 🟠 Haute | ⏱️ 4j

---

### Epic 23 : Notifications

#### T-103 · Modèle et API notifications
- Table `notifications_config` : id, template_id, event_type, channels (jsonb), config (jsonb), enabled
- `POST /api/templates/:id/notifications` — configurer
- `GET /api/templates/:id/notifications` — lister
- `PUT /api/templates/:id/notifications/:id` — modifier
- `DELETE /api/templates/:id/notifications/:id` — supprimer
- ⛓️ T-027 | 🟡 Moyenne | ⏱️ 1.5j

#### T-104 · Canal : Notifications in-app
- Table `notifications_inbox` : id, user_id, type, title, message, read, created_at
- Création d'une notification à chaque événement configuré
- `GET /api/notifications` — notifications non lues
- `PUT /api/notifications/:id/read` — marquer comme lue
- Icône cloche dans le header avec compteur
- ⛓️ T-103, T-083 | 🟠 Haute | ⏱️ 2j

#### T-105 · Canal : Email
- Service d'envoi d'email via SMTP (lettre crate en Rust)
- Configuration SMTP au niveau instance (settings)
- Templates d'email pour chaque type d'événement
- Support i18n dans les emails
- ⛓️ T-103 | 🟡 Moyenne | ⏱️ 2j

#### T-106 · Canal : Webhook sortant
- POST vers l'URL configurée avec payload JSON
- Signature HMAC du payload
- Retry en cas d'échec (3 tentatives avec backoff)
- ⛓️ T-103 | 🟡 Moyenne | ⏱️ 1j

---

### Epic 24 : Paramètres — Interface frontend

#### T-107 · Page Paramètres — Instance
- Accessible uniquement aux admins
- Affichage et modification de tous les paramètres par défaut
- Formulaire avec les clés prédéfinies et leurs valeurs
- ⛓️ T-033, T-083 | 🟡 Moyenne | ⏱️ 1.5j

#### T-108 · Page Paramètres — Workspace / Projet / Pipeline
- Même interface que T-107, contextualisée par niveau
- Indication visuelle de l'origine de chaque valeur (héritée vs surchargée)
- Bouton "Réinitialiser" pour supprimer la surcharge et revenir à l'héritage
- ⛓️ T-033, T-083 | 🟡 Moyenne | ⏱️ 2j

---

### Epic 25 : UI — Finitions MVP

#### T-109 · Thème sombre / clair
- Variables CSS Tailwind pour les deux thèmes
- Toggle dans les préférences utilisateur
- Mode clair par défaut
- Persistance du choix en base (champ `users.theme`)
- ⛓️ T-004 | 🟢 Basse | ⏱️ 1.5j

#### T-110 · Système de notifications toast
- Composant toast réutilisable (succès, erreur, info, warning)
- Notifications lors des événements UI (sauvegarde, exécution, erreur)
- Auto-dismiss configurable
- ⛓️ T-004 | 🟢 Basse | ⏱️ 1j

#### T-111 · Page Connexions (frontend)
- Liste des connexions du workspace
- Formulaire de création/modification (champs dynamiques selon le type de connecteur)
- Bouton "Tester la connexion"
- Indicateur d'état (connecté / erreur)
- ⛓️ T-025, T-083 | 🟡 Moyenne | ⏱️ 2j

#### T-112 · Page Plugins (frontend)
- Liste des plugins installés dans le workspace
- Upload d'un nouveau plugin (drag-and-drop)
- Détail d'un plugin : manifest, documentation, icône
- Bouton désinstaller
- ⛓️ T-069, T-083 | 🟡 Moyenne | ⏱️ 2j

#### T-113 · Page Triggers (frontend)
- Dans l'éditeur de template : onglet "Triggers"
- Liste des triggers configurés
- Formulaire de création par type (CRON builder visuel, config webhook, file watcher, etc.)
- Toggle on/off
- ⛓️ T-078, T-087 | 🟡 Moyenne | ⏱️ 2j

---

### Epic 26 : Documentation

#### T-114 · Documentation d'installation
- Guide complet dans `integrateur-deploy/docs/installation.md`
- Prérequis, installation Docker, configuration .env, premier lancement
- Troubleshooting des erreurs courantes
- ⛓️ T-005 | 🟡 Moyenne | ⏱️ 1.5j

#### T-115 · Documentation API
- Documentation Markdown de tous les endpoints
- Exemples de requêtes/réponses (curl)
- Description des codes d'erreur
- ⛓️ T-042 | 🟡 Moyenne | ⏱️ 2j

#### T-116 · Documentation des plugins
- Guide de développement de plugins WASM
- Format du manifest, interface à implémenter
- Exemple de plugin connecteur minimal
- ⛓️ T-068 | 🟡 Moyenne | ⏱️ 1.5j

#### T-117 · README des repos
- README détaillé pour chaque repo : description, installation dev, architecture, contribution
- ⛓️ T-001 | 🟢 Basse | ⏱️ 1j

---

### Epic 27 : Application desktop (Tauri)

> Ajouté en v2.1 — voir spec section 21. Les IDs T-145+ sont volontairement hors séquence pour ne pas renuméroter les tâches existantes.

#### T-145 · Intégration Tauri v2 dans integrateur-frontend
- Initialiser Tauri v2 sous `src-tauri/` (projet Rust, tauri.conf.json)
- Build SvelteKit statique (`adapter-static`) embarqué dans l'application
- Configuration fenêtre (taille, titre, icône) et capabilities/permissions Tauri
- Lancement dev (`tauri dev`) et build local (`tauri build`) fonctionnels
- ⛓️ T-004 | 🟠 Haute | ⏱️ 2j

#### T-146 · Connexion multi-instances et stockage sécurisé des tokens
- Écran de gestion des instances : ajout/suppression d'URL de serveur, bascule rapide
- Adaptation du client HTTP (base URL dynamique selon l'instance active)
- Stockage du refresh token dans le trousseau OS (Windows Credential Manager / macOS Keychain / Secret Service) via plugin Tauri
- Persistance de la configuration locale (instance active, préférences)
- ⛓️ T-145, T-082 | 🟠 Haute | ⏱️ 2j

#### T-147 · Intégrations natives
- Notifications système natives (succès/échec d'exécution) via le plugin notification
- Icône de zone de notification (tray) : statut des exécutions, raccourcis, quitter
- Auto-update signé (plugin updater, manifest JSON sur GitHub Releases)
- ⛓️ T-146 | 🟡 Moyenne | ⏱️ 2j

#### T-148 · Packaging et distribution
- Workflow GitHub Actions matrix : Windows (MSI + NSIS), macOS (.dmg), Linux (.deb + AppImage)
- Signature des binaires (Windows code signing, notarisation macOS) — documentée
- Attachement des binaires aux releases GitHub du repo frontend
- Génération du manifest d'auto-update
- ⛓️ T-145, T-008 | 🟡 Moyenne | ⏱️ 2j

---

## Phase 2 — Post-MVP

---

### Epic 28 : Connecteurs avancés

#### T-118 · Connecteur Snowflake
- Connexion via REST API ou driver ODBC
- Lecture SQL, écriture bulk (COPY INTO)
- ⛓️ T-061 | 🟡 Moyenne | ⏱️ 3j

#### T-119 · Connecteur BigQuery
- API REST Google Cloud, auth par service account
- Lecture SQL, écriture streaming insert ou load job
- ⛓️ T-061 | 🟡 Moyenne | ⏱️ 3j

#### T-120 · Connecteur Amazon S3
- Listing, download, upload de fichiers
- Config : bucket, région, credentials IAM
- ⛓️ T-061 | 🟡 Moyenne | ⏱️ 2j

#### T-121 · Connecteur Email (IMAP / SMTP)
- IMAP : lecture, filtrage, extraction pièces jointes
- SMTP : envoi avec templates
- ⛓️ T-061 | 🟡 Moyenne | ⏱️ 2.5j

#### T-122 · Connecteur Scraping HTTP
- Requête HTTP GET, parsing HTML avec sélecteurs CSS
- Gestion redirections, cookies, user-agent
- ⛓️ T-061, T-059 | 🟡 Moyenne | ⏱️ 2j

---

### Epic 29 : Scripting avancé

#### T-123 · Support Go → WASM (TinyGo)
- Nœud `script/go`, injection/extraction données
- ⛓️ T-036 | 🟡 Moyenne | ⏱️ 4j

#### T-124 · Support Rust → WASM
- Nœud `script/rust`, template de code pré-rempli
- ⛓️ T-036 | 🟡 Moyenne | ⏱️ 3j

---

### Epic 30 : Notifications avancées

#### T-125 · Canal Slack
- Envoi via webhook Slack ou Slack API
- ⛓️ T-103 | 🟡 Moyenne | ⏱️ 1.5j

#### T-126 · Canal Discord
- Envoi via webhook Discord
- ⛓️ T-103 | 🟡 Moyenne | ⏱️ 1j

#### T-127 · Canal SMS
- Envoi via API Twilio ou similaire
- ⛓️ T-103 | 🟡 Moyenne | ⏱️ 1.5j

---

### Epic 31 : Améliorations

#### T-128 · OAuth2 Apple
- Flow OAuth2 Apple (Sign in with Apple)
- ⛓️ T-021 | 🟡 Moyenne | ⏱️ 2j

#### T-129 · Intégration Vault externe
- Support optionnel HashiCorp Vault pour les secrets
- Fallback sur AES en base si Vault non configuré
- ⛓️ T-024 | 🟡 Moyenne | ⏱️ 2.5j

#### T-130 · Diff visuel entre versions
- Comparaison côte-à-côte de deux versions de template
- Nœuds ajoutés/supprimés/modifiés mis en surbrillance
- Connexions modifiées
- ⛓️ T-087, T-029 | 🟡 Moyenne | ⏱️ 3j

#### T-131 · Passage à WebSocket
- Remplacer le polling par WebSocket pour les logs en temps réel et le statut d'exécution
- Fallback sur polling si WebSocket non supporté
- ⛓️ T-093 | 🟡 Moyenne | ⏱️ 3j

---

### Epic 32 : Application desktop avancée

#### T-149 · Deep-linking
- Enregistrement du protocole `integrateur://` (Windows/macOS/Linux)
- Ouverture directe d'un template, d'une exécution ou d'un workspace depuis un lien
- ⛓️ T-146 | 🟡 Moyenne | ⏱️ 1j

#### T-150 · Moteur WASM embarqué (exécution locale)
- Intégration du moteur Wasmtime (crate partagée avec `integrateur-engine`) dans le cœur Tauri
- Exécution locale de pipelines sans instance serveur (connecteurs fichiers et BDD locales)
- Sélecteur "exécution locale / distante" dans l'éditeur
- ⛓️ T-145, T-041 | 🟡 Moyenne | ⏱️ 5j

#### T-151 · Mode hors-ligne
- Cache local des templates (SQLite embarqué)
- Édition hors-ligne, synchronisation à la reconnexion
- Détection de conflits de version (avertissement + choix utilisateur)
- ⛓️ T-146, T-150 | 🟢 Basse | ⏱️ 4j

---

## Phase 3 — Évolution

---

### Epic 33 : Connecteurs messaging

#### T-132 · Connecteur Kafka
- Producteur et consommateur, config brokers/topic/group, sérialisation JSON/Avro
- ⛓️ T-061 | 🟡 Moyenne | ⏱️ 3j

#### T-133 · Connecteur RabbitMQ
- Publish/consume, config AMQP URL/queue/routing key
- ⛓️ T-061 | 🟡 Moyenne | ⏱️ 2.5j

#### T-134 · Connecteur Redis Streams
- XREAD/XREADGROUP et XADD
- ⛓️ T-061 | 🟡 Moyenne | ⏱️ 2j

---

### Epic 34 : Marketplace

#### T-135 · Marketplace backend
- API publique de publication de plugins
- Versioning des plugins, reviews, téléchargements
- ⛓️ T-069 | 🟢 Basse | ⏱️ 4j

#### T-136 · Marketplace frontend
- Catalogue avec recherche, filtres, tri par popularité
- Page de détail, bouton d'installation
- ⛓️ T-135, T-112 | 🟢 Basse | ⏱️ 3j

---

### Epic 35 : Collaboration

#### T-137 · Édition collaborative temps réel
- Synchronisation du canvas via WebSocket (CRDT)
- Curseurs multi-utilisateurs
- Verrouillage optimiste des nœuds
- ⛓️ T-087, T-131 | 🟢 Basse | ⏱️ 8j

---

### Epic 36 : API publique et SDK

#### T-138 · API publique OpenAPI
- Documentation auto-générée (utoipa ou paperclip)
- Auth par API key
- Rate limiting par clé
- ⛓️ T-010, T-022 | 🟡 Moyenne | ⏱️ 3j

#### T-139 · SDK JavaScript / TypeScript
- Package NPM, méthodes typées, documentation
- ⛓️ T-138 | 🟢 Basse | ⏱️ 3j

#### T-140 · SDK Python
- Package pip, support async, documentation
- ⛓️ T-138 | 🟢 Basse | ⏱️ 3j

---

### Epic 37 : Déploiement distribué

#### T-141 · Architecture orchestrateur + workers
- Orchestrateur dispatche les jobs via message queue (Redis ou NATS)
- Workers exécutent les pipelines (moteur WASM)
- Scaling horizontal des workers
- ⛓️ T-042, T-074 | 🟢 Basse | ⏱️ 8j

#### T-142 · Monitoring des workers
- Heartbeat, détection de pannes, redistribution des tâches
- Dashboard cluster
- ⛓️ T-141, T-102 | 🟢 Basse | ⏱️ 4j

---

### Epic 38 : Préparation SaaS

#### T-143 · Rate limiting et quotas
- Rate limiting sur l'API (par IP et par API key)
- Quotas par workspace : nb d'exécutions, volume, stockage
- ⛓️ T-010, T-033 | 🟡 Moyenne | ⏱️ 3j

#### T-144 · Module de facturation
- Intégration Stripe ou Paddle
- Plans : gratuit, pro, enterprise
- Suivi de la consommation par workspace
- ⛓️ T-143 | 🟢 Basse | ⏱️ 5j

---

## Récapitulatif

| Phase | Epics | Tâches | Estimation totale |
|-------|-------|--------|-------------------|
| Phase 1 — MVP | 27 epics | T-001 → T-117 + T-145 → T-148 (desktop) | ~223 jours/homme |
| Phase 2 — Post-MVP | 5 epics | T-118 → T-131 + T-149 → T-151 (desktop) | ~44 jours/homme |
| Phase 3 — Évolution | 6 epics | T-132 → T-144 | ~51.5 jours/homme |
| **Total** | **38 epics** | **151 tâches** | **~318.5 jours/homme** |

---

## Chemin critique et ordre de démarrage (Phase 1)

### Sprint 1 (Semaine 1-2) — Fondations
- T-001 → T-009 : Repos, scaffolding, Docker, PostgreSQL, CI/CD, gRPC proto
- **Livrable** : les 3 services tournent en local avec Docker Compose, se pingent en gRPC

### Sprint 2 (Semaine 3-4) — Backend core
- T-010 → T-012 : Actix Web structure, erreurs, repositories
- T-019 → T-022 : Auth (email + OAuth2), middleware JWT
- T-081 : i18n frontend
- **Livrable** : on peut s'inscrire, se connecter, et le JWT protège les routes

### Sprint 3 (Semaine 5-6) — Entités métier
- T-013 → T-018 : Organisations, workspaces, projets (API)
- T-024 → T-025 : Connexions
- T-026 → T-029 : Templates CRUD + versionnement
- T-032 → T-033 : Settings hiérarchiques
- **Livrable** : structure complète orga → workspace → projet → template avec versioning

### Sprint 4 (Semaine 7-9) — Moteur WASM
- T-034 → T-042 : Serveur gRPC, runtime Wasmtime, JIT, AOT, orchestrateur, API exécution
- T-043 → T-049 : Tous les nœuds de contrôle de flux
- **Livrable** : on peut exécuter un pipeline simple via l'API

### Sprint 5 (Semaine 10-12) — Nœuds et connecteurs
- T-050 → T-055 : Nœuds de transformation
- T-056 → T-057 : Scripting JS + Python
- T-058 → T-060 : Parsers
- T-061 → T-067 : Connecteurs MVP
- T-068 → T-070 : Système de plugins
- **Livrable** : pipelines complets avec vrais connecteurs et scripts

### Sprint 6 (Semaine 13-16) — Frontend éditeur
- T-082 → T-086 : Pages login, dashboard, projets
- T-087 → T-094 : Éditeur Rete.js complet
- T-095 → T-096 : Mode debug
- **Livrable** : éditeur visuel fonctionnel, on peut créer et exécuter des pipelines

### Sprint 7 (Semaine 17-19) — Triggers, logs, stats, finitions
- T-071 → T-073 : Gestion d'erreurs, checkpointing
- T-074 → T-080 : Triggers + variables
- T-097 → T-102 : Logs, audit, statistiques
- T-103 → T-106 : Notifications
- T-107 → T-113 : Pages settings, connexions, plugins, triggers
- T-109 → T-110 : Thème, toasts
- T-114 → T-117 : Documentation
- **Livrable** : MVP web complet

### Sprint 8 (Semaine 20-21) — Application desktop
- T-145 → T-148 : Intégration Tauri, connexion multi-instances, intégrations natives, packaging
- **Livrable** : application desktop installable (Windows/macOS/Linux) connectée à une instance — MVP complet

---

*— Fin du document de tâches —*
