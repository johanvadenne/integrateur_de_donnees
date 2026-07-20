# Intégrateur de Données — Spécifications Techniques Complètes

> **Version** : 2.1 — ajout de l'application desktop Tauri (section 21)
> **Date** : 2 juillet 2026 (v2.0 : 30 mars 2026)
> **Statut** : Validé — prêt pour développement
> **Licence** : AGPLv3 ou BSL (à finaliser)
> **Hébergement code** : GitHub (multi-repo)

---

## Table des matières

1. [Introduction](#1-introduction)
2. [Architecture technique](#2-architecture-technique)
3. [Structure multi-repo](#3-structure-multi-repo)
4. [Organisations, workspaces et projets](#4-organisations-workspaces-et-projets)
5. [Authentification et gestion des utilisateurs](#5-authentification-et-gestion-des-utilisateurs)
6. [Système de permissions (RBAC)](#6-système-de-permissions-rbac)
7. [Moteur d'exécution WebAssembly](#7-moteur-dexécution-webassembly)
8. [Communication API ↔ Moteur (gRPC)](#8-communication-api--moteur-grpc)
9. [Support multi-langage](#9-support-multi-langage)
10. [Nœuds de contrôle de flux](#10-nœuds-de-contrôle-de-flux)
11. [Nœuds de transformation](#11-nœuds-de-transformation)
12. [Système de plugins WASM](#12-système-de-plugins-wasm)
13. [Connecteurs (sources et destinations)](#13-connecteurs-sources-et-destinations)
14. [Connexions et gestion des secrets](#14-connexions-et-gestion-des-secrets)
15. [Templates et versionnement](#15-templates-et-versionnement)
16. [Variables d'environnement et paramètres configurables](#16-variables-denvironnement-et-paramètres-configurables)
17. [Triggers et déclencheurs](#17-triggers-et-déclencheurs)
18. [Exécution des pipelines](#18-exécution-des-pipelines)
19. [Gestion des erreurs et résilience](#19-gestion-des-erreurs-et-résilience)
20. [Interface utilisateur](#20-interface-utilisateur)
21. [Application desktop (Tauri)](#21-application-desktop-tauri)
22. [Dashboard de statistiques](#22-dashboard-de-statistiques)
23. [Mode debug pas-à-pas](#23-mode-debug-pas-à-pas)
24. [Logs et monitoring](#24-logs-et-monitoring)
25. [Notifications](#25-notifications)
26. [Base de données et persistance](#26-base-de-données-et-persistance)
27. [Sécurité](#27-sécurité)
28. [Internationalisation (i18n)](#28-internationalisation-i18n)
29. [Tests et qualité](#29-tests-et-qualité)
30. [Guide d'installation et déploiement](#30-guide-dinstallation-et-déploiement)
31. [Roadmap](#31-roadmap)
32. [Récapitulatif de la stack technique](#32-récapitulatif-de-la-stack-technique)

---

## 1. Introduction

### 1.1 Contexte

L'intégration de données est un enjeu central pour les entreprises modernes. Les outils existants (Airflow, n8n, Prefect, Airbyte) offrent des solutions fonctionnelles mais souffrent souvent de limitations en matière de performance, d'ergonomie ou de polyvalence d'exécution. Ce projet vise à créer un intégrateur de données de nouvelle génération, conçu pour répondre aux exigences de 2026 : rapidité, sécurité, interface intuitive et support multi-langage.

### 1.2 Objectifs du projet

- Offrir une interface visuelle user-friendly basée sur un éditeur de flux node-based (Svelte + Rete.js)
- Garantir des performances élevées grâce à un moteur d'exécution compilé (Rust + WebAssembly) isolé dans un container dédié
- Permettre l'exécution de code utilisateur dans plusieurs langages (JavaScript, Python, Go, Rust) de manière sandboxée
- Supporter de multiples sources et destinations de données via un système de plugins WASM extensible
- Intégrer un système de versionnement natif des templates
- Proposer un système de configuration hiérarchique (instance → workspace → projet → pipeline → nœud)
- Proposer une application desktop multi-plateforme (Tauri) réutilisant le même frontend Svelte
- Offrir un dashboard de statistiques complet et configurable
- Supporter le mode debug pas-à-pas avec breakpoints sur les nœuds
- Être open source (AGPLv3 ou BSL) avec une architecture préparée pour un futur SaaS

### 1.3 Public cible

Data engineers, développeurs back-end, équipes data/BI, et utilisateurs métier souhaitant automatiser des flux de données sans coder (mode visuel).

### 1.4 Profil de l'équipe

Développeur solo fullstack. Niveau intermédiaire en Rust, à l'aise avec Svelte, découverte de Rete.js.

---

## 2. Architecture technique

### 2.1 Vue d'ensemble

L'architecture est composée de trois services indépendants communiquant entre eux, déployés via Docker sur un VPS / serveur dédié.

| Couche | Technologie | Rôle | Déploiement |
|--------|-------------|------|-------------|
| Reverse Proxy | Nginx | Routage, TLS, cache statique | Container Docker |
| Frontend | Svelte + Rete.js + Tailwind CSS | Éditeur visuel, interface utilisateur | Container Docker |
| Application desktop | Tauri v2 (Rust + Svelte) | Client lourd multi-plateforme (même UI que le web) | Binaire natif (Windows / macOS / Linux) |
| Backend / API | Actix Web (Rust) | API REST, authentification, orchestration | Container Docker |
| Moteur d'exécution | Wasmtime (Rust) + gRPC | Exécution sandboxée des pipelines | Container Docker isolé |
| Base de données | PostgreSQL | Utilisateurs, permissions, templates, logs, config | Container Docker |
| Stockage fichiers | Système de fichiers local | Fichiers uploadés, logs d'exécution | Volume Docker |

### 2.2 Diagramme d'architecture

```
                         ┌──────────────────────┐
                         │     Utilisateur       │
                         │   (Navigateur web)    │
                         └──────────┬───────────┘
                                    │ HTTPS
                                    ▼
                         ┌──────────────────────┐
                         │       Nginx          │
                         │  (TLS, reverse proxy) │
                         └─────┬──────────┬─────┘
                               │          │
                    /app/*     │          │  /api/*
                               ▼          ▼
              ┌─────────────────┐   ┌──────────────────┐
              │   Svelte SPA    │   │   Actix Web API  │
              │  (Rete.js +     │   │   (Rust)         │
              │   Tailwind)     │   │                  │
              └─────────────────┘   └──────┬───────────┘
                                           │
                              ┌────────────┼────────────┐
                              │            │            │
                              ▼            ▼            ▼
                    ┌──────────────┐ ┌──────────┐ ┌──────────────┐
                    │  PostgreSQL  │ │ Fichiers  │ │ Moteur WASM  │
                    │  (jsonb)     │ │ (local)   │ │ (Wasmtime)   │
                    └──────────────┘ └──────────┘ │              │
                                                  │   ◄─ gRPC ─►│
                                                  │              │
                                                  │  ┌────────┐  │
                                                  │  │Plugins │  │
                                                  │  │ WASM   │  │
                                                  │  └────────┘  │
                                                  └──────┬───────┘
                                                         │
                                                         ▼
                                              ┌────────────────────┐
                                              │    Connecteurs     │
                                              │ API │ BDD │Fichiers│
                                              │Cloud│Email│Scraping│
                                              └────────────────────┘
```

### 2.3 Communication entre services

| De → Vers | Protocole | Usage |
|-----------|-----------|-------|
| Frontend → API | HTTP REST (JSON) | CRUD, authentification, configuration |
| Frontend → API | HTTP Polling | Mises à jour temps réel (logs, statut) |
| Desktop (Tauri) → API | HTTPS REST (JSON) + Polling | Mêmes usages que le frontend web, vers une instance distante |
| API → Moteur WASM | gRPC (protobuf) | Soumission d'exécution, streaming de logs, contrôle |
| API → PostgreSQL | SQL (sqlx) | Persistance de toutes les données applicatives |
| Moteur → Connecteurs | Natif Rust / plugins WASM | Lecture/écriture de données |

> **Évolution prévue** : remplacer le polling frontend par WebSocket pour un meilleur temps réel.

---

## 3. Structure multi-repo

Le projet est organisé en trois repositories GitHub indépendants :

| Repository | Contenu | Langage principal |
|------------|---------|-------------------|
| `integrateur-api` | Backend Actix Web, migrations PostgreSQL, définitions gRPC (.proto) | Rust |
| `integrateur-engine` | Moteur d'exécution WASM, runtime des plugins, serveur gRPC | Rust |
| `integrateur-frontend` | Application Svelte, éditeur Rete.js, pages, composants + application desktop Tauri (`src-tauri/`) | Svelte / TypeScript / Rust |

Un quatrième repository optionnel peut héberger la documentation et les fichiers Docker Compose :

| Repository | Contenu |
|------------|---------|
| `integrateur-deploy` | `docker-compose.yml`, configuration Nginx, scripts de déploiement, documentation |

### 3.1 Versioning inter-repos

- Les définitions gRPC (fichiers `.proto`) sont partagées via un sous-module Git ou un package publié
- Chaque repo suit le versioning sémantique (semver)
- Les releases sont coordonnées : une release de l'intégrateur correspond à un triplet de versions (api vX, engine vY, frontend vZ)
- L'application desktop Tauri suit la version du frontend (même repo, release binaire jointe à la release GitHub)

---

## 4. Organisations, workspaces et projets

### 4.1 Hiérarchie

```
Instance (serveur)
  └── Organisation
        └── Workspace
              └── Projet
                    └── Pipeline (template)
                          └── Nœud
```

### 4.2 Organisation

- Entité racine regroupant des utilisateurs
- Un utilisateur peut appartenir à plusieurs organisations
- Chaque organisation a un propriétaire et des membres avec des rôles
- Prépare le multi-tenant pour le futur SaaS

### 4.3 Workspace

- Espace de travail au sein d'une organisation
- Contient des projets, des connexions partagées, et des paramètres de configuration
- Les connexions aux sources de données sont créées au niveau workspace par un admin
- Isolation des données entre workspaces

### 4.4 Projet

- Regroupement logique de pipelines au sein d'un workspace
- Organisation par dossiers et tags
- Permet de structurer les flux par domaine métier ou équipe

---

## 5. Authentification et gestion des utilisateurs

### 5.1 Méthodes d'authentification

| Méthode | Priorité | Détails |
|---------|----------|---------|
| Email + mot de passe | MVP | Hachage argon2, validation mot de passe fort |
| OAuth2 — Google | MVP | Login via compte Google |
| OAuth2 — GitHub | MVP | Login via compte GitHub |
| OAuth2 — Microsoft | MVP | Login via compte Microsoft |
| OAuth2 — Apple | Post-MVP | Login via compte Apple |

### 5.2 Gestion des sessions

- Access token JWT (durée courte : 15 minutes)
- Refresh token (durée longue : 7 jours), stocké en base
- Rotation automatique du refresh token à chaque utilisation
- Révocation possible d'une session spécifique ou de toutes les sessions
- Logs de connexion : IP, user agent, date, statut (succès/échec)

### 5.3 Endpoints d'authentification

```
POST   /api/auth/register          Inscription
POST   /api/auth/login             Connexion (email + password)
POST   /api/auth/login/google      OAuth2 Google
POST   /api/auth/login/github      OAuth2 GitHub
POST   /api/auth/login/microsoft   OAuth2 Microsoft
POST   /api/auth/refresh           Rafraîchir le token
POST   /api/auth/logout            Déconnexion
GET    /api/users/me               Profil courant
PUT    /api/users/me               Mise à jour du profil
PUT    /api/users/me/password       Changement de mot de passe
GET    /api/users/me/sessions       Sessions actives
DELETE /api/users/me/sessions/:id   Révoquer une session
```

---

## 6. Système de permissions (RBAC)

### 6.1 Rôles au niveau organisation

| Rôle | Droits |
|------|--------|
| Owner | Tout, y compris supprimer l'organisation et gérer la facturation |
| Admin | Gérer les membres, les workspaces, les paramètres |
| Member | Accéder aux workspaces auxquels il est assigné |

### 6.2 Rôles au niveau workspace

| Rôle | Droits |
|------|--------|
| Admin | Créer/supprimer des projets, gérer les connexions partagées, gérer les membres |
| Editor | Créer/modifier/exécuter des pipelines, voir les connexions |
| Viewer | Consulter les pipelines et les logs, pas de modification |

### 6.3 Permissions par template

En plus des rôles workspace, des permissions granulaires peuvent être définies par template :
- Owner (créateur par défaut)
- Editor (peut modifier et exécuter)
- Viewer (consultation seule)

---

## 7. Moteur d'exécution WebAssembly

### 7.1 Principe général

Le moteur d'exécution est un service isolé (container Docker séparé) qui reçoit des demandes d'exécution de l'API backend via gRPC. Chaque pipeline est compilé vers WebAssembly (WASM) et exécuté dans une sandbox Wasmtime.

> **Note d'implémentation (v1, juillet 2026)** : l'orchestrateur exécute le DAG
> **nativement en Rust** (performance maximale, aucun overhead) ; la sandbox
> Wasmtime est réservée au code non fiable — scripts utilisateur (QuickJS,
> RustPython) et plugins WASM — qui est précisément ce qui doit être isolé.
> La compilation JIT/AOT « du template entier » (§7.2) est réinterprétée ainsi :
> JIT = chargement des modules scripts à la volée en dev, AOT = précompilation
> et cache des modules WASM (scripts/plugins) pour la production.

### 7.2 Deux modes d'exécution

#### 7.2.1 Mode Développement (JIT)

- Compilation Just-In-Time du template vers WASM
- Temps de compilation rapide, exécution légèrement plus lente que le natif
- Feedback instantané pour le prototypage et le débogage
- Support du mode debug pas-à-pas (breakpoints)

#### 7.2.2 Mode Production (AOT)

- Compilation Ahead-Of-Time avec optimisations complètes (Cranelift)
- Module WASM précompilé, mis en cache et réutilisé
- Performance quasi-native (~95% du natif), latence de démarrage < 10ms
- Artefact WASM versionné et stocké avec hash SHA-256

#### 7.2.3 Comparaison

| Critère | Mode Dev (JIT) | Mode Prod (AOT) |
|---------|----------------|------------------|
| Compilation | À la volée | Précompilé et optimisé |
| Vitesse d'exécution | ~80% du natif | ~95% du natif |
| Temps de démarrage | < 100ms | < 10ms |
| Debug pas-à-pas | Oui | Non |
| Cas d'usage | Développement, test, debug | Pipelines planifiés, production |
| Sandboxing | Complet | Complet |

### 7.3 Runtime

**Wasmtime** est le runtime WASM retenu. Développé par la Bytecode Alliance (Mozilla, Fastly, Intel), il offre un support natif WASI, une API Rust de premier ordre, et un compilateur AOT mature (Cranelift).

### 7.4 Sécurité et isolation

- Chaque exécution tourne dans une sandbox WASM isolée
- Aucun accès direct au système de fichiers ou au réseau hors capabilities WASI explicites
- Limites de mémoire et de temps d'exécution configurables (par défaut au niveau instance, surchargeable à chaque niveau de la hiérarchie)
- Fuel-based execution pour le timeout CPU

---

## 8. Communication API ↔ Moteur (gRPC)

### 8.1 Service gRPC

Le moteur WASM expose un serveur gRPC avec les méthodes suivantes :

```protobuf
service EngineService {
  // Soumettre un pipeline pour exécution
  rpc ExecutePipeline(ExecuteRequest) returns (stream ExecutionEvent);

  // Exécuter en mode debug (pas-à-pas)
  rpc DebugPipeline(stream DebugCommand) returns (stream DebugEvent);

  // Compiler un pipeline en AOT
  rpc CompilePipeline(CompileRequest) returns (CompileResponse);

  // Vérifier la santé du moteur
  rpc HealthCheck(Empty) returns (HealthResponse);

  // Annuler une exécution en cours
  rpc CancelExecution(CancelRequest) returns (CancelResponse);
}
```

### 8.2 Types d'événements d'exécution

```protobuf
message ExecutionEvent {
  oneof event {
    NodeStarted node_started = 1;      // Un nœud commence son exécution
    NodeCompleted node_completed = 2;  // Un nœud a terminé (avec métriques)
    NodeFailed node_failed = 3;        // Un nœud a échoué (avec erreur)
    LogEntry log_entry = 4;            // Ligne de log (niveau configurable)
    PipelineCompleted completed = 5;   // Pipeline terminé (succès)
    PipelineFailed failed = 6;         // Pipeline terminé (échec)
    CheckpointSaved checkpoint = 7;    // Checkpoint sauvegardé
    DataPreview data_preview = 8;      // Aperçu des données à un nœud
  }
}
```

---

## 9. Support multi-langage

### 9.1 Langages de scripting utilisateur

| Langage | Runtime embarqué | Priorité | Cas d'usage |
|---------|------------------|----------|-------------|
| JavaScript | QuickJS (compilé en WASM) | P1 — MVP | Transformations légères, logique métier |

> **Note d'implémentation (v1, juillet 2026)** : les deux runtimes P1 sont livrés,
> compilés en `wasm32-wasip1` et exécutés dans la sandbox Wasmtime — fuel (CPU),
> limite mémoire, aucune capability WASI hors stdio :
> - **JavaScript** : **Boa** (moteur JS en Rust pur). Contrat : `input` global,
>   dernière expression = sortie.
> - **Python** : **RustPython** + stdlib gelée (json, re, math, datetime,
>   collections…). Contrat : `input` global, affecter `output`.
>
> Le contrat hôte↔invité (stdin JSON `{code, input}` → stdout JSON) est
> indépendant du moteur : QuickJS pourra remplacer Boa sans changer l'hôte.
| Python | RustPython ou Pyodide | P1 — MVP | Data wrangling, analytics |
| Go | TinyGo → WASM | P2 — Post-MVP | Traitements lourds, concurrence |
| Rust | Compilation native → WASM | P2 — Post-MVP | Performance maximale, modules custom |

### 9.2 Parsers de données natifs (Rust)

Parsers intégrés au moteur, disponibles comme nœuds préconstruits :

| Format | Crate Rust | Nœud |
|--------|------------|------|
| JSON | serde_json | `parser/json` |
| CSV | csv | `parser/csv` |
| XML | quick-xml | `parser/xml` |
| HTML | scraper | `parser/html` |
| YAML | serde_yaml | `parser/yaml` |
| TOML | toml | `parser/toml` |
| Excel (.xlsx) | calamine + rust_xlsxwriter | `parser/excel` |
| Parquet | parquet (arrow-rs) | `parser/parquet` |
| Avro | apache-avro | `parser/avro` |

### 9.3 Éditeur de code intégré

L'interface inclut un éditeur de code (CodeMirror ou Monaco Editor) intégré dans Svelte pour les nœuds de type script, avec coloration syntaxique, autocomplétion basique, et affichage inline des erreurs.

---

## 10. Nœuds de contrôle de flux

Tous les nœuds suivants sont disponibles dès le MVP :

### 10.1 If / Else (branchement conditionnel)

- Évalue une condition sur les données entrantes
- Deux ports de sortie : `true` et `false`
- Condition configurable : expression simple ou script

### 10.2 Switch / Case (branchement multiple)

- Évalue une valeur contre plusieurs cas
- N ports de sortie (un par cas) + un port `default`
- Support des expressions de comparaison et des regex

### 10.3 For Each (boucle sur une liste)

- Itère sur une liste d'éléments (tableau, résultats d'une requête)
- Exécute un sous-graphe pour chaque élément
- Collecte les résultats en sortie
- Paramètre de parallélisme configurable (1 = séquentiel, N = N éléments en parallèle)

### 10.4 Retry (réessai avec délai)

- Réexécute un nœud en cas d'échec
- Configuration : nombre max de tentatives, délai entre tentatives, backoff exponentiel
- Conditions de retry configurables (certaines erreurs seulement)

### 10.5 Wait / Delay (pause)

- Pause configurable entre deux étapes
- Durée fixe ou expression dynamique
- Utile pour le rate limiting ou l'attente d'un processus externe

### 10.6 Exécution parallèle

- Certaines branches d'un flux peuvent s'exécuter en parallèle
- Le moteur détecte automatiquement les branches indépendantes
- Nœud de synchronisation (join) pour attendre la fin de toutes les branches parallèles

### 10.7 Sous-flux (Sub-pipeline)

- Un nœud peut référencer un autre template par son ID
- Passage de paramètres en entrée, récupération des résultats en sortie
- Le sous-flux est exécuté dans le même contexte d'exécution
- Supporte la récursion (avec protection contre les boucles infinies)

---

## 11. Nœuds de transformation

| Nœud | Description | Priorité |
|------|-------------|----------|
| Filter | Filtrage de lignes selon une condition | MVP |
| Map / Transform | Transformation de chaque ligne (renommage, calculs, formatage) | MVP |
| Merge / Join | Fusion de deux sources (inner/left/outer join, union) | MVP |
| Aggregate | Agrégation : count, sum, avg, min, max, group by | MVP |
| Sort | Tri par un ou plusieurs champs (asc/desc) | MVP |
| Deduplicate | Suppression des doublons sur une ou plusieurs clés | MVP |
| Script (JS/Python) | Transformation libre via code utilisateur | MVP |

---

## 12. Système de plugins WASM

### 12.1 Principe

Dès le MVP, des tiers (ou l'utilisateur lui-même) peuvent créer des connecteurs et nœuds custom sous forme de plugins WASM. Le plugin est un module WASM qui implémente une interface prédéfinie.

### 12.2 Structure d'un plugin

```
mon-plugin/
├── manifest.json        # Métadonnées, version, interface déclarée
├── plugin.wasm          # Module WASM compilé
├── icon.svg             # Icône pour l'éditeur visuel
├── README.md            # Documentation
└── config-schema.json   # Schéma JSON des paramètres configurables
```

### 12.3 Manifest

```json
{
  "name": "connector-salesforce",
  "version": "1.0.0",
  "type": "connector",
  "author": "communauté",
  "description": "Connecteur Salesforce (lecture/écriture)",
  "interface": "connector/v1",
  "capabilities": ["read", "write", "schema"],
  "config_schema": "config-schema.json"
}
```

### 12.4 Interface plugin

Les plugins de type `connector` implémentent le même trait que les connecteurs natifs :
- `connect(config) → Result<Connection>`
- `read(connection, query) → Result<DataStream>`
- `write(connection, data) → Result<WriteResult>`
- `schema(connection) → Result<DataSchema>`

Les plugins de type `transformer` implémentent :
- `transform(input_data, config) → Result<OutputData>`

### 12.5 Cycle de vie

1. L'utilisateur upload un plugin (fichier `.wasm` + manifest) via l'interface ou l'API
2. Le moteur valide le manifest et les capabilities déclarées
3. Le plugin est enregistré dans le registry du workspace
4. Le nœud correspondant apparaît dans la bibliothèque de l'éditeur visuel
5. À l'exécution, le plugin est chargé dans la sandbox WASM avec les mêmes restrictions que les templates natifs

---

## 13. Connecteurs (sources et destinations)

### 13.1 Architecture des connecteurs

Chaque connecteur implémente un trait Rust commun :

- **connect** — authentification et ouverture de connexion
- **read** — lecture de données (streaming ligne par ligne ou batch selon le connecteur)
- **write** — écriture de données avec gestion des conflits
- **schema** — introspection de la structure des données

Un connecteur configuré peut servir en lecture ET en écriture dans le même flux, à condition d'avoir été configuré avec les deux capabilities lors de sa création.

### 13.2 Connecteurs prévus

| Catégorie | Connecteurs | Priorité | Direction |
|-----------|-------------|----------|-----------|
| API | REST (GET/POST/PUT/DELETE), GraphQL | P1 — MVP | Lecture / Écriture |
| Bases de données | PostgreSQL, MySQL, MongoDB, SQLite | P1 — MVP | Lecture / Écriture |
| Fichiers | CSV, Excel (.xlsx), JSON, XML, Parquet | P1 — MVP | Lecture / Écriture |
| Cloud & Data Warehouse | Snowflake, BigQuery, Amazon S3 | P2 — Post-MVP | Lecture / Écriture |
| Email | IMAP (lecture), SMTP (envoi) | P2 — Post-MVP | Lecture / Écriture |
| Scraping | HTTP/HTML (avec parsing intégré) | P2 — Post-MVP | Lecture |
| Messaging | Kafka, RabbitMQ, Redis Streams | P3 — Évolution | Lecture / Écriture |

### 13.3 Transit des données

Les données transitent entre nœuds selon deux modes, configurables par connecteur :

- **Streaming** (ligne par ligne) : pour les gros volumes, réduit l'empreinte mémoire
- **Batch** (tout charger, traiter, écrire) : plus simple, adapté aux petits volumes

---

## 14. Connexions et gestion des secrets

### 14.1 Connexions au niveau workspace

Les connexions aux sources de données sont des entités à part entière, créées au niveau workspace par un admin. Elles sont réutilisables par tous les pipelines du workspace (selon les permissions).

```
Workspace
  └── Connexions
        ├── "BDD Production" (PostgreSQL, read-only)
        ├── "API CRM" (REST, read/write)
        └── "Bucket S3 Data" (S3, read/write)
```

### 14.2 Stockage des secrets

| Méthode | Détails | Priorité |
|---------|---------|----------|
| Chiffrement en base (AES-256) | Secrets chiffrés dans PostgreSQL, clé de chiffrement en variable d'environnement | MVP |
| Vault externe (HashiCorp Vault, Infisical) | Intégration optionnelle pour les déploiements en entreprise | Post-MVP |

### 14.3 Endpoints connexions

```
POST   /api/workspaces/:id/connections           Créer une connexion
GET    /api/workspaces/:id/connections           Lister les connexions
GET    /api/workspaces/:id/connections/:id       Détail d'une connexion
PUT    /api/workspaces/:id/connections/:id       Modifier une connexion
DELETE /api/workspaces/:id/connections/:id       Supprimer une connexion
POST   /api/workspaces/:id/connections/:id/test  Tester la connexion
```

---

## 15. Templates et versionnement

### 15.1 Format de template

Chaque pipeline est stocké sous forme de template JSON, exportable et importable.

#### Structure

```json
{
  "metadata": {
    "schema_version": "1.0",
    "id": "tpl_a1b2c3d4",
    "name": "Import CSV → PostgreSQL",
    "project_id": "prj_x1y2z3",
    "author": "user@example.com",
    "created_at": "2026-03-30T10:00:00Z",
    "updated_at": "2026-03-30T14:30:00Z",
    "version": "1.2.0",
    "commit_message": "Ajout du filtre sur les lignes vides",
    "tags": ["import", "csv", "production"]
  },
  "variables": {
    "source_path": { "type": "string", "default": "/data/input.csv" },
    "target_table": { "type": "string", "default": "users" }
  },
  "nodes": [
    {
      "id": "node_001",
      "type": "connector/csv_reader",
      "position": { "x": 100, "y": 200 },
      "config": {
        "connection_id": "conn_file_local",
        "path": "{{var.source_path}}",
        "delimiter": ";"
      },
      "error_handling": {
        "on_error": "stop",
        "log_verbosity": "info"
      }
    },
    {
      "id": "node_002",
      "type": "control/if_else",
      "position": { "x": 400, "y": 200 },
      "config": {
        "condition": "row.name != '' && row.email != ''"
      }
    },
    {
      "id": "node_003",
      "type": "connector/postgresql_writer",
      "position": { "x": 700, "y": 150 },
      "config": {
        "connection_id": "conn_pg_prod",
        "table": "{{var.target_table}}",
        "mode": "upsert",
        "conflict_key": "email"
      },
      "error_handling": {
        "on_error": "continue",
        "log_verbosity": "debug"
      }
    }
  ],
  "edges": [
    { "source": "node_001", "target": "node_002", "source_port": "output", "target_port": "input" },
    { "source": "node_002", "target": "node_003", "source_port": "true", "target_port": "input" }
  ]
}
```

### 15.2 Stockage

Les templates sont stockés en PostgreSQL dans une colonne `jsonb`. Requêtes SQL sur les métadonnées + export JSON brut possible.

### 15.3 Versionnement des templates

- Chaque sauvegarde crée une nouvelle version immuable
- Numérotation sémantique (v1.0.0, v1.1.0, v2.0.0)
- Comparaison entre deux versions (diff visuel)
- Rollback instantané (crée une nouvelle version à partir d'une ancienne)
- Message de commit optionnel à chaque sauvegarde

### 15.4 Versionnement des artefacts WASM compilés

- Chaque compilation AOT génère un artefact versionné
- Stocké avec hash SHA-256 pour l'intégrité
- Redéploiement d'une version antérieure sans recompilation

### 15.5 Audit trail

- Journal complet : qui a modifié quoi, quand
- Traçabilité pour conformité (RGPD, audit interne)
- Export de l'historique en JSON ou CSV

---

## 16. Variables d'environnement et paramètres configurables

### 16.1 Variables injectables

Les pipelines supportent des variables injectables dans la configuration des nœuds via la syntaxe `{{...}}` :

| Type | Syntaxe | Exemple |
|------|---------|---------|
| Variable d'environnement | `{{env.NOM}}` | `{{env.API_KEY}}` |
| Variable de template | `{{var.nom}}` | `{{var.source_path}}` |
| Variable système | `{{sys.nom}}` | `{{sys.current_date}}`, `{{sys.workspace_id}}` |

Les variables de template sont définies dans le template et peuvent avoir des valeurs par défaut. Elles sont surchargées à l'exécution.

### 16.2 Hiérarchie des paramètres configurables

Chaque paramètre par défaut (timeout, mémoire max, verbosité des logs, retry, etc.) est configurable à chaque niveau de la hiérarchie. Chaque niveau hérite du précédent et peut le surcharger :

```
Instance (valeurs globales par défaut)
  └── Workspace (surcharge pour ce workspace)
        └── Projet (surcharge pour ce projet)
              └── Pipeline (surcharge pour ce pipeline)
                    └── Nœud (surcharge pour ce nœud)
```

#### Exemple de résolution

Si un nœud ne définit pas de `max_memory`, le moteur cherche dans le pipeline, puis le projet, puis le workspace, puis l'instance. La première valeur trouvée est utilisée.

### 16.3 Paramètres configurables

| Paramètre | Description | Défaut instance |
|-----------|-------------|-----------------|
| `max_memory_mb` | Mémoire max par exécution | 512 MB |
| `max_execution_time_s` | Timeout d'exécution | 3600s (1h) |
| `default_log_verbosity` | Niveau de log par défaut | `info` |
| `default_on_error` | Comportement par défaut en cas d'erreur | `stop` |
| `default_retry_count` | Nombre de retry par défaut | 0 |
| `default_retry_delay_ms` | Délai entre retries | 1000ms |
| `default_batch_size` | Taille de batch par défaut | 1000 |
| `default_parallel_branches` | Nombre max de branches parallèles | 4 |
| `checkpoint_enabled` | Activer le checkpointing par défaut | `true` |
| `data_preview_max_rows` | Lignes max dans le data preview | 100 |

### 16.4 Interface de configuration

Chaque niveau de la hiérarchie possède une page "Paramètres" dans l'interface, affichant les valeurs effectives (héritées ou surchargées) avec indication visuelle de l'origine de chaque valeur.

---

## 17. Triggers et déclencheurs

### 17.1 Types de triggers

| Trigger | Description | Priorité |
|---------|-------------|----------|
| Manuel | Bouton "Run" depuis l'interface ou appel API | MVP |
| CRON | Planification horaire (expression CRON) | MVP |
| Webhook entrant | Réception d'un POST HTTP externe déclenche le pipeline | MVP |
| Surveillance de fichier | Nouveau fichier dans un dossier déclenche le pipeline | MVP |
| Trigger BDD | Changement dans une table PostgreSQL (via LISTEN/NOTIFY) | MVP |

### 17.2 Configuration des triggers

Chaque pipeline peut avoir plusieurs triggers simultanés. La configuration est stockée dans le template :

```json
{
  "triggers": [
    { "type": "cron", "expression": "0 */6 * * *" },
    { "type": "webhook", "path": "/hooks/tpl_a1b2c3d4", "secret": "{{env.WEBHOOK_SECRET}}" },
    { "type": "file_watcher", "path": "/data/incoming/", "pattern": "*.csv" }
  ]
}
```

### 17.3 Webhook entrant

- Chaque pipeline avec un trigger webhook reçoit une URL unique
- Authentification par secret (header ou query param)
- Le body du webhook est injecté comme données d'entrée du premier nœud

---

## 18. Exécution des pipelines

### 18.1 Mode d'exécution

L'exécution est **asynchrone** : l'API retourne immédiatement un ID d'exécution, et le pipeline tourne en arrière-plan sur le moteur WASM isolé.

```
POST /api/templates/:id/execute
→ { "execution_id": "exec_xyz", "status": "queued" }

GET /api/executions/:id
→ { "status": "running", "current_node": "node_003", "progress": 65 }
```

### 18.2 File d'attente (Job Queue)

Les exécutions sont placées dans une file d'attente (implémentée via PostgreSQL ou Redis) et traitées par le moteur WASM dans l'ordre.

### 18.3 Exécution partielle

Depuis l'éditeur, l'utilisateur peut sélectionner un sous-ensemble de nœuds et exécuter uniquement cette portion du flux (utile pour le debug).

### 18.4 Transit des données

| Mode | Comportement | Adapté à |
|------|-------------|----------|
| Streaming | Les données passent ligne par ligne entre les nœuds | Gros volumes, mémoire limitée |
| Batch | Toutes les données sont chargées en mémoire puis passées au nœud suivant | Petits volumes, transformations complexes |

Le mode est configurable par connecteur et par nœud.

---

## 19. Gestion des erreurs et résilience

### 19.1 Comportement par nœud

Chaque nœud a deux paramètres d'erreur configurables :

| Paramètre | Options | Défaut |
|-----------|---------|--------|
| `on_error` | `stop` (arrête le pipeline), `continue` (log et passe au suivant) | `stop` |
| `log_verbosity` | `error`, `warn`, `info`, `debug`, `trace` | `info` |

### 19.2 Checkpointing

- Le moteur sauvegarde un checkpoint après chaque nœud terminé avec succès
- En cas d'échec, un pipeline peut être repris depuis le dernier checkpoint
- Le checkpoint contient : l'état du flux, les données intermédiaires, le nœud courant
- Stocké en base PostgreSQL (jsonb) ou sur disque pour les gros volumes

### 19.3 Reprise d'exécution

```
POST /api/executions/:id/resume
→ Reprend l'exécution depuis le dernier checkpoint
```

### 19.4 Limites de volume

Pas de limite par défaut, mais configurable à chaque niveau de la hiérarchie (instance → workspace → projet → pipeline) :
- Nombre max de lignes par exécution
- Taille max des données en mémoire
- Durée max d'exécution

---

## 20. Interface utilisateur

### 20.1 Stack frontend

| Technologie | Rôle |
|-------------|------|
| Svelte / SvelteKit | Framework frontend |
| Rete.js v2 | Éditeur node-based |
| Tailwind CSS | Styling utilitaire |
| CodeMirror ou Monaco | Éditeur de code intégré |

### 20.2 Style visuel

- **Minimaliste et clean**, inspiré de Linear et Vercel
- Mode clair par défaut, mode sombre en option
- Typographie sobre, espacement généreux, couleurs neutres avec accents

### 20.3 Pages de l'application

| Page | Description |
|------|-------------|
| Login / Register | Connexion, inscription, OAuth2 |
| Dashboard | Résumé : dernières exécutions, pipelines actifs, alertes |
| Organisations | Gestion des organisations et workspaces |
| Projets | Liste des projets dans un workspace |
| Éditeur de flux | Canvas Rete.js, bibliothèque de nœuds, panel de propriétés |
| Historique d'exécution | Liste et détail des exécutions passées |
| Statistiques | Dashboard de graphiques configurables |
| Connexions | Gestion des connexions aux sources de données |
| Plugins | Catalogue et gestion des plugins installés |
| Paramètres | Configuration hiérarchique (instance/workspace/projet) |
| Profil | Paramètres utilisateur, sessions, préférences |

### 20.4 Éditeur visuel (Rete.js)

- Bibliothèque de nœuds dans un panel latéral gauche (catégories : connecteurs, transformateurs, contrôle, scripts, parsers, plugins)
- Canvas central avec zoom, pan, minimap
- Panel de propriétés latéral droit (configuration du nœud sélectionné)
- Connexion visuelle entre ports typés avec validation en temps réel
- Glisser-déposer depuis le panel vers le canvas
- Icônes et couleurs distinctives par type de nœud
- Aperçu des données (data preview) au clic sur un nœud exécuté
- Barre d'outils : Run, Run Prod, Debug, Sauvegarder, Version, Exporter

### 20.5 Internationalisation

L'interface est disponible en français et en anglais (i18n). La langue est configurable dans les préférences utilisateur.

---

## 21. Application desktop (Tauri)

### 21.1 Principe

En complément du frontend web, l'intégrateur est distribué sous forme d'**application lourde multi-plateforme** (Windows, macOS, Linux) construite avec **Tauri v2**.

- **Un seul codebase UI** : l'application desktop embarque le même build Svelte que le frontend web (build statique via `adapter-static`)
- **Cœur natif en Rust** : les intégrations système (trousseau de clés, notifications, tray) sont implémentées en commandes Tauri (Rust), cohérent avec le reste de la stack
- **Hébergement** : dans le repo `integrateur-frontend`, sous le dossier `src-tauri/`
- **Léger** : Tauri s'appuie sur la WebView du système (WebView2 sur Windows, WKWebView sur macOS, WebKitGTK sur Linux) — binaire de quelques Mo, contrairement à Electron

### 21.2 Architecture

```
┌────────────────────────────────────────────┐
│        Application desktop (Tauri v2)      │
│                                            │
│  ┌──────────────────┐  ┌────────────────┐  │
│  │  WebView système │  │  Cœur Rust     │  │
│  │  (Svelte SPA,    │◄─┤  (commandes    │  │
│  │   même build     │IPC│   Tauri :      │  │
│  │   que le web)    │  │  keyring, tray,│  │
│  │                  │  │  notifications)│  │
│  └────────┬─────────┘  └────────────────┘  │
└───────────┼────────────────────────────────┘
            │ HTTPS (REST + polling)
            ▼
   ┌──────────────────┐
   │  Instance serveur │
   │  (Nginx → API)    │
   └──────────────────┘
```

L'application desktop est un **client** : elle se connecte à une instance serveur (auto-hébergée ou SaaS futur) exactement comme le navigateur. Aucune logique métier dupliquée.

### 21.3 Fonctionnalités

| Fonctionnalité | Description | Priorité |
|----------------|-------------|----------|
| Connexion multi-instances | Sélecteur d'URL d'instance, plusieurs instances enregistrées, bascule rapide | MVP |
| Stockage sécurisé des tokens | Refresh token stocké dans le trousseau OS (Windows Credential Manager, macOS Keychain, Secret Service) via le plugin Tauri correspondant | MVP |
| Notifications système natives | Événements d'exécution (succès/échec) relayés en notifications OS | MVP |
| Icône de zone de notification (tray) | Accès rapide, statut des exécutions en cours, raccourcis | MVP |
| Auto-update | Mise à jour automatique signée (plugin updater Tauri) | MVP |
| Deep-linking | Ouverture directe d'un template via `integrateur://` | Post-MVP |
| Moteur WASM embarqué | Exécution locale de pipelines sans instance serveur (embarque le moteur Wasmtime) | Post-MVP |
| Mode hors-ligne | Édition locale de templates avec synchronisation à la reconnexion | Post-MVP |

### 21.4 Distribution

| Plateforme | Format |
|------------|--------|
| Windows | MSI + NSIS (.exe) |
| macOS | .dmg / .app (signé + notarisé) |
| Linux | .deb + AppImage |

- Builds automatisés via GitHub Actions (matrix Windows/macOS/Linux)
- Binaires attachés aux releases GitHub du repo `integrateur-frontend`
- Auto-update via le plugin updater Tauri (manifest JSON signé hébergé sur GitHub Releases)

---

## 22. Dashboard de statistiques

### 22.1 Emplacement

Page dédiée « Statistiques » accessible depuis le menu principal. Accessible au niveau workspace et au niveau projet.

### 22.2 Graphiques disponibles

Tous les graphiques sont **configurables** par l'utilisateur (période, filtres, type de graphique).

| Graphique | Description | Type suggéré |
|-----------|-------------|--------------|
| Exécutions dans le temps | Nombre d'exécutions par jour/semaine/mois | Graphique en barres ou courbe |
| Taux de succès / échec | Pourcentage de succès vs échec sur une période | Donut ou barres empilées |
| Durée moyenne d'exécution | Évolution de la durée moyenne des exécutions | Courbe avec min/max/avg |
| Volume de données traité | Lignes et octets traités par jour/semaine/mois | Graphique en aires |
| Top pipelines exécutés | Classement des pipelines les plus exécutés | Barres horizontales |
| Top erreurs fréquentes | Classement des erreurs les plus courantes | Tableau ou barres |
| Performance par nœud | Temps d'exécution moyen par nœud (identifier les goulots) | Heatmap ou barres |

### 22.3 Personnalisation

- L'utilisateur peut ajouter, supprimer et réorganiser les widgets du dashboard
- Chaque widget est configurable : période (7j, 30j, 90j, custom), filtres (par pipeline, par projet, par statut), type de graphique
- La disposition du dashboard est sauvegardée par utilisateur

---

## 23. Mode debug pas-à-pas

### 23.1 Principe

L'éditeur visuel intègre un mode debug qui permet d'exécuter un pipeline nœud par nœud, avec inspection des données à chaque étape.

### 23.2 Fonctionnalités

- **Breakpoints** : l'utilisateur peut placer des breakpoints sur n'importe quel nœud (clic droit → "Ajouter un breakpoint")
- **Exécution pas-à-pas** : le pipeline s'arrête à chaque breakpoint, l'utilisateur peut inspecter les données puis continuer
- **Inspection des données** : à chaque arrêt, affichage des données d'entrée et de sortie du nœud courant (tableau paginé)
- **Variables watch** : possibilité de surveiller des variables spécifiques tout au long de l'exécution
- **Contrôles** : Play (continuer jusqu'au prochain breakpoint), Step (exécuter le nœud suivant), Stop (arrêter l'exécution)
- **Mise en surbrillance** : le nœud en cours d'exécution est visuellement mis en évidence sur le canvas

### 23.3 Communication

Le mode debug utilise le flux gRPC bi-directionnel `DebugPipeline` : le frontend envoie des commandes (continue, step, stop) et reçoit des événements (breakpoint atteint, données disponibles).

---

## 24. Logs et monitoring

### 24.1 Stockage des logs

| Type | Stockage | Détails |
|------|----------|---------|
| Logs d'exécution | Fichiers sur disque | Un fichier par exécution, rotation configurable |
| Métadonnées d'exécution | PostgreSQL | Statut, durée, volume, erreurs (résumé) |
| Audit trail | PostgreSQL | Toutes les actions utilisateur |

### 24.2 Export vers système externe

Les logs fichier sont structurés (JSON lines) et peuvent être collectés par un agent externe (Promtail, Filebeat) pour envoi vers Loki, Elasticsearch, ou tout autre système de centralisation.

### 24.3 Rétention et archivage

- La rétention des logs est configurable au niveau instance et workspace
- Options : durée de rétention (30, 60, 90 jours, illimité), archivage automatique (compression et déplacement vers un stockage froid)
- Les métadonnées d'exécution en base suivent la même politique de rétention

### 24.4 Console de logs en temps réel

Dans l'éditeur visuel, une console affiche les logs en temps réel pendant l'exécution (via polling de l'API). Le niveau de verbosité est configurable.

---

## 25. Notifications

### 25.1 Canaux disponibles

Tous les canaux sont configurables par pipeline et par type d'événement.

| Canal | Détails | Priorité |
|-------|---------|----------|
| In-app | Notification dans l'interface (cloche) | MVP |
| Email | Via SMTP configurable | MVP |
| Webhook | POST vers une URL configurée | MVP |
| Slack | Via webhook Slack ou app Slack | Post-MVP |
| Discord | Via webhook Discord | Post-MVP |
| SMS | Via API SMS (Twilio ou similaire) | Post-MVP |

### 25.2 Événements déclencheurs

| Événement | Description |
|-----------|-------------|
| `execution.success` | Pipeline terminé avec succès |
| `execution.failure` | Pipeline terminé en erreur |
| `execution.timeout` | Pipeline dépassant la durée max |
| `execution.started` | Pipeline démarré |
| `node.failure` | Un nœud spécifique a échoué |
| `trigger.fired` | Un trigger a été déclenché |

### 25.3 Configuration

```json
{
  "notifications": [
    {
      "event": "execution.failure",
      "channels": ["email", "slack"],
      "config": {
        "email": { "to": ["admin@example.com"] },
        "slack": { "webhook_url": "{{env.SLACK_WEBHOOK}}" }
      }
    }
  ]
}
```

---

## 26. Base de données et persistance

### 26.1 Schéma PostgreSQL (tables principales)

| Table | Description |
|-------|-------------|
| `organizations` | Organisations |
| `workspaces` | Workspaces au sein d'une organisation |
| `projects` | Projets au sein d'un workspace |
| `users` | Comptes utilisateurs |
| `user_organizations` | Association utilisateurs ↔ organisations (avec rôle) |
| `user_workspaces` | Association utilisateurs ↔ workspaces (avec rôle) |
| `oauth_accounts` | Comptes OAuth2 liés (Google, GitHub, Microsoft, Apple) |
| `sessions` | Sessions actives (refresh tokens) |
| `login_logs` | Journal des connexions |
| `templates` | Pipelines (métadonnées) |
| `template_versions` | Versions des templates (contenu jsonb) |
| `template_permissions` | Permissions par template |
| `connections` | Connexions aux sources de données (secrets chiffrés) |
| `compiled_artifacts` | Artefacts WASM compilés (AOT) |
| `executions` | Exécutions de pipelines (statut, métriques) |
| `checkpoints` | Checkpoints pour reprise d'exécution |
| `triggers` | Configuration des triggers par pipeline |
| `schedules` | Planifications CRON |
| `notifications_config` | Configuration des notifications |
| `audit_log` | Audit trail complet |
| `settings_instance` | Paramètres globaux de l'instance |
| `settings_workspace` | Paramètres par workspace |
| `settings_project` | Paramètres par projet |
| `settings_pipeline` | Paramètres par pipeline |
| `plugins` | Plugins WASM installés |
| `stats_executions` | Données agrégées pour le dashboard de statistiques |

### 26.2 Stockage fichiers (local)

| Répertoire | Contenu |
|-----------|---------|
| `/data/uploads/` | Fichiers uploadés par les utilisateurs |
| `/data/logs/` | Logs d'exécution (JSON lines) |
| `/data/plugins/` | Modules WASM des plugins |
| `/data/artifacts/` | Artefacts WASM compilés (AOT) |
| `/data/checkpoints/` | Données de checkpoint (gros volumes) |

---

## 27. Sécurité

| Domaine | Mesure |
|---------|--------|
| Authentification | JWT + refresh tokens, OAuth2 multi-provider |
| Autorisation | RBAC (organisation + workspace + template) |
| Chiffrement en transit | TLS via Nginx |
| Chiffrement des secrets | AES-256 en base, option Vault externe |
| Sandbox WASM | Isolation complète, pas d'accès système hôte |
| Limites de ressources | Mémoire, CPU, durée configurables par niveau |
| Audit | Journal complet de toutes les actions et exécutions |
| Webhooks | Authentification par secret (HMAC) |
| gRPC | Communication interne chiffrée (mTLS optionnel) |

---

## 28. Internationalisation (i18n)

- Deux langues au MVP : **français** et **anglais**
- Architecture i18n extensible (fichiers de traduction JSON par langue)
- La langue est configurable dans les préférences utilisateur
- Fallback sur l'anglais si une clé de traduction manque
- Les messages d'erreur du moteur sont également internationalisés

---

## 29. Tests et qualité

### 29.1 Stratégie de tests

| Type | Portée | Outil |
|------|--------|-------|
| Tests unitaires (Rust) | Logique métier, parsers, moteur | `cargo test` |
| Tests unitaires (Svelte) | Composants, stores, utilitaires | Vitest |
| Tests d'intégration | API endpoints + PostgreSQL | `cargo test` + base de test |

### 29.2 Qualité du code

- Linting Rust : `clippy`
- Linting Svelte/TS : ESLint + Prettier
- Formatage Rust : `rustfmt`
- CI/CD : pipeline automatisé sur GitHub Actions (build, lint, test, Docker build)

### 29.3 Documentation

- Documentation technique en Markdown dans chaque repo
- Documentation API manuelle en Markdown (endpoints, payloads, exemples)
- Guide d'installation et de déploiement (voir section 30)
- README détaillé par repo

---

## 30. Guide d'installation et déploiement

### 30.1 Prérequis

- Docker et Docker Compose
- Serveur avec minimum 4 Go de RAM, 2 CPU
- Nom de domaine (optionnel, pour TLS)

### 30.2 Installation rapide

```bash
# Cloner le repo de déploiement
git clone https://github.com/[user]/integrateur-deploy.git
cd integrateur-deploy

# Copier et éditer la configuration
cp .env.example .env
nano .env

# Lancer l'application
docker compose up -d
```

### 30.3 Variables d'environnement requises

```env
# Base de données
DATABASE_URL=postgresql://user:password@db:5432/integrateur

# Sécurité
JWT_SECRET=your-secret-key
ENCRYPTION_KEY=your-aes-256-key

# OAuth2
GOOGLE_CLIENT_ID=...
GOOGLE_CLIENT_SECRET=...
GITHUB_CLIENT_ID=...
GITHUB_CLIENT_SECRET=...
MICROSOFT_CLIENT_ID=...
MICROSOFT_CLIENT_SECRET=...

# gRPC (communication API ↔ Moteur)
ENGINE_GRPC_URL=http://engine:50051

# Fichiers
DATA_DIR=/data
```

### 30.4 Architecture Docker Compose

```yaml
services:
  nginx:       # Reverse proxy (ports 80, 443)
  frontend:    # Svelte SPA
  api:         # Actix Web
  engine:      # Moteur WASM (gRPC :50051)
  db:          # PostgreSQL
```

---

## 31. Roadmap

### Phase 1 — MVP

- Moteur d'exécution WASM (JIT + AOT) isolé avec communication gRPC
- Éditeur visuel Svelte + Rete.js complet
- Organisations, workspaces, projets
- Authentification (email + OAuth2 Google/GitHub/Microsoft)
- RBAC (organisation + workspace + template)
- Tous les nœuds de contrôle (if/else, switch, foreach, retry, wait)
- Tous les nœuds de transformation (filter, map, merge, aggregate, sort, deduplicate)
- Sous-flux paramétrés, exécution parallèle
- Connecteurs MVP : API REST, PostgreSQL, MySQL, MongoDB, SQLite, CSV, Excel, JSON, XML
- Scripting JS (QuickJS) et Python (RustPython)
- Système de plugins WASM
- Variables injectables et paramètres configurables hiérarchiques
- Versionnement des templates et artefacts WASM
- Triggers : manuel, CRON, webhook, file watcher, trigger BDD
- Exécution async avec job queue et checkpointing
- Mode debug pas-à-pas avec breakpoints
- Gestion d'erreur configurable par nœud
- Logs fichier avec export externe
- Notifications in-app, email, webhook
- Dashboard de statistiques configurable
- Application desktop Tauri (Windows/macOS/Linux) : connexion multi-instances, tokens sécurisés, notifications natives, tray, auto-update
- i18n français + anglais
- Tests unitaires + intégration
- Documentation Markdown + guide d'installation

### Phase 2 — Post-MVP

- Connecteurs : Snowflake, BigQuery, S3, Email (IMAP/SMTP), Scraping HTTP
- Scripting Go et Rust (compilation → WASM)
- Notifications Slack, Discord, SMS
- OAuth2 Apple
- Vault externe (HashiCorp Vault)
- Diff visuel entre versions de templates
- Passage de polling à WebSocket pour le temps réel
- Desktop : deep-linking (`integrateur://`), moteur WASM embarqué (exécution locale), mode hors-ligne avec synchronisation

### Phase 3 — Évolution

- Connecteurs messaging : Kafka, RabbitMQ, Redis Streams
- Marketplace de plugins communautaires
- Mode collaboratif temps réel (édition simultanée)
- API publique documentée (OpenAPI) + SDK JS/Python
- Déploiement distribué (orchestrateur + workers)
- Rate limiting + quotas par workspace
- Facturation (préparation SaaS)

---

## 32. Récapitulatif de la stack technique

| Composant | Technologie | Justification |
|-----------|-------------|---------------|
| Serveur web | Nginx | Robuste, performant, TLS natif |
| Backend API | Actix Web (Rust) | Performance, sécurité mémoire, async natif |
| Moteur d'exécution | Wasmtime (Rust) | Standard WASI, AOT mature, Bytecode Alliance |
| Communication interne | gRPC (tonic) | Performant, typé, bi-directionnel, streaming |
| Frontend | Svelte / SvelteKit | Léger, réactif, excellent DX |
| Application desktop | Tauri v2 | Client lourd léger (WebView système), cœur Rust, même UI Svelte que le web |
| Éditeur de flux | Rete.js v2 | Node-based editor flexible et extensible |
| CSS | Tailwind CSS | Utilitaire, rapide, cohérent |
| Éditeur de code | CodeMirror ou Monaco | Coloration syntaxique, autocomplétion |
| Base de données | PostgreSQL | Fiable, jsonb natif, écosystème riche |
| JS Runtime (sandbox) | QuickJS | Léger, compilable en WASM, conforme ES2023 |
| Python Runtime (sandbox) | RustPython | Écrit en Rust, intégration native |
| Containerisation | Docker + Docker Compose | Déploiement reproductible, isolation |
| CI/CD | GitHub Actions | Intégré à GitHub, gratuit pour l'open source |
| Tests Rust | cargo test | Intégré au langage |
| Tests Svelte | Vitest | Rapide, compatible Vite/SvelteKit |
| i18n | Fichiers JSON | Simple, extensible |

---

*— Fin du document de spécifications —*
