# Autres sujets (déploiement, config, dette, conformité)

## A1 — `ENCRYPTION_KEY` absente du déploiement par défaut {#a1}
**Gravité : Élevée — fonctionnalité cassée en production**

Le chiffrement des secrets de connexion exige `ENCRYPTION_KEY` ; sans elle,
`crypto::cipher` renvoie une erreur ([crypto.rs:14](../integrateur-api/src/crypto.rs#L14)).
Or le `docker-compose.yml` **ne transmet pas** cette variable au service `api`
([docker-compose.yml:19](../integrateur-deploy/docker-compose.yml#L19)).

**Conséquence** : sur un déploiement « tel quel », **toute création de connexion
avec des credentials échoue** (500). Le cœur de l'outil (connecter des sources) est
inopérant par défaut.

**Recommandation** :
- Ajouter `ENCRYPTION_KEY: ${ENCRYPTION_KEY:?ENCRYPTION_KEY requis}` au service `api` (même schéma bloquant que `JWT_SECRET`).
- Documenter la génération (`openssl rand -hex 32`) dans [installation.md](../integrateur-deploy/docs/installation.md) et l'ajouter au `.env.example` de deploy.
- Prévoir une **stratégie de rotation** de clé (versionner la clé, rechiffrer) et sa perte (les secrets deviennent illisibles).

## A2 — Valeurs par défaut de configuration dangereuses {#a2}
**Gravité : Critique** (relevée — voir [SA1](05-securite-approfondie.md#sa1) pour la chaîne d'exploitation complète)

- `JWT_SECRET` a pour défaut `"dev-only-change-me"` ([config.rs:32](../integrateur-api/src/config.rs#L32)) ; `.env.example` propose `change-me-in-production` ([.env.example:10](../integrateur-api/.env.example#L10)). En Docker c'est imposé (`:?`), mais un lancement **hors Docker** démarre avec un secret trivial → forge de JWT.
- `API_HOST` / `ENGINE_HOST` par défaut à `0.0.0.0`.

**Recommandation** : refuser de démarrer en mode production si `JWT_SECRET` vaut le
défaut ou fait moins de N octets ; lier le moteur à `127.0.0.1` par défaut quand
il est co-localisé (voir [S6](01-securite.md#s7)).

## A3 — Durcissement du reverse proxy {#a3}
**Gravité : Moyenne** (recoupe [S3](01-securite.md#s5))

`nginx.conf` pose `X-Frame-Options`, `X-Content-Type-Options`, `Referrer-Policy`
(bien), mais **HSTS et CSP sont commentés** et il n'y a **pas de limitation de débit**
au niveau proxy.

**Recommandation** : activer HSTS + CSP avec le TLS ; ajouter un `limit_req` nginx
sur `/api/auth/` et `/api/hooks/` en complément du rate limiting applicatif.

## A4 — Observabilité & exploitation {#a4}
**Gravité : Faible**

- Logs structurés via `tracing` + `TracingLogger` en place ([main.rs:52](../integrateur-api/src/main.rs#L52)).
- Endpoint `/api/health` avec état BDD + moteur ([client.ts:69](../integrateur-frontend/src/lib/api/client.ts#L69)).
- **Manque** (à confirmer) : métriques (Prometheus), corrélation d'ID de requête de bout en bout API→moteur, et rétention/rotation des logs d'exécution et d'audit.

**Recommandation** : exposer des métriques, propager un `request_id`/`execution_id`
dans tous les logs, définir une politique de rétention pour `login_logs`, `audit`,
`executions` (purge/partitionnement).

## A5 — Qualité, tests, CI {#a5}
**Point positif**

- Bonne **couverture de tests unitaires** sur les zones critiques : crypto, JWT, RBAC, sandbox fichiers, `quote_ident`, connecteurs (round-trips SQL/HTTP conditionnés par variables d'env), sandbox WASM (boucle infinie, OOM, pas d'accès FS).
- Workflows CI présents dans chaque repo (`.github/workflows/ci.yml`).

**Recommandation** : ajouter des tests de **non-régression sécurité** (SSRF bloquée,
TLS exigé, CORS strict en prod) et des tests d'intégration bout-en-bout.

## A6 — Points projet / gouvernance {#a6}
**Gravité : Faible**

- **Licence non tranchée** (AGPLv3 vs BSL) — [README](../README.md) mentionne le choix à faire (spec §1). À décider avant diffusion publique / premier push GitHub.
- Migrations SQL nombreuses et datées ([integrateur-api/migrations/](../integrateur-api/migrations/)) : vérifier la présence d'**index** sur les colonnes de filtrage/tri les plus sollicitées (`executions`, `audit`, `login_logs`, `sessions.refresh_token_hash`, `triggers.webhook_path`) — _à auditer, non couvert ici_.
- Fichiers de logs de dev présents à la racine (`check.log`, `front-build.log`, `front-dev.log`, `.local-logs/`) : s'assurer qu'ils sont bien ignorés par git et ne contiennent pas de secrets.

---

# Compléments — revue approfondie multi-agents (2026-07-20)

## A7 — Ordonnanceur non concurrent (bloquant avant scaling horizontal) {#a7}
**Gravité : Moyenne (dette à tracer)**

`scheduler.rs` sélectionne les triggers dus **sans `FOR UPDATE SKIP LOCKED`** et est
documenté comme mono-instance (commentaire en tête de fichier).

**Conséquence** : en déploiement **multi-instances**, chaque instance verra les mêmes
triggers dus → **double déclenchement garanti** des exécutions planifiées.

**Recommandation** : `SELECT … FOR UPDATE SKIP LOCKED` (ou advisory locks) sur la
sélection des triggers avant tout scaling horizontal. À traiter en même temps que la
dénormalisation des stats ([P16](03-performance.md#p16)).

## A8 — Timeout d'exécution inefficace sur les nœuds CPU-bound {#a8}
**Gravité : Moyenne**

`max_execution_time_s` est bien appliqué via `tokio::time::timeout` + `select!` sur
l'annulation, **mais** il ne se déclenche qu'aux points `.await`. Les nœuds au travail
**synchrone CPU-bound** (`sort`, `aggregate`, `join`, parsing, évaluation d'expressions
sur gros batch) exécutés sur le runtime async ne rendent pas la main : la future est
abandonnée mais **le calcul continue** et occupe un worker Tokio
([orchestrator.rs:55](../integrateur-engine/src/orchestrator.rs#L55)). Le pipeline
signale « timeout » alors que le CPU tourne encore. Le **mode debug** n'a même aucun
timeout.

**Recommandation** : exécuter le travail bloquant via `spawn_blocking` sur un pool
dédié et/ou insérer des points de coopération (vérifier deadline/`cancel` entre lignes
dans les boucles chaudes des transforms et parsers). Appliquer le timeout au debug.

## A9 — Export CSV d'audit incomplet (bug fonctionnel) {#a9}
**Gravité : Faible (fonctionnel)**

L'export CSV de l'audit réutilise la pagination : il **n'exporte qu'une page** (≈ la
première tranche), pas l'historique complet attendu d'un export
([audit.rs:74](../integrateur-api/src/handlers/audit.rs#L74)). S'ajoute au risque de
CSV injection déjà noté ([S19](01-securite.md#s19)).

**Recommandation** : exporter en flux la totalité (curseur), avec quoting CSV correct.

## A10 — Listes non paginées (par nature bornées) {#a10}
**Gravité : Faible**

`triggers::list_schedules`, `templates::list_workspace`, `orgs/workspaces::members`,
`plugins::list`, `presets::list` renvoient tout le contenu du workspace/org. Volume
normalement modéré, mais à paginer par cohérence si un workspace grossit.

## Note — confirmations positives de la revue

La revue approfondie a **confirmé** l'absence d'IDOR, d'injection SQL et d'élévation
de privilège dans les handlers, ainsi qu'une **posture d'index SQL solide** (sessions,
triggers, executions, audit, login_logs, inbox, oauth_states). Seuls
`scan_file_watchers` et `db_listener` de l'ordonnanceur ne sont couverts par aucun
index partiel (seq scan périodique, impact faible car table `triggers` petite).

---

## Récapitulatif des actions rapides (quick wins)

1. Câbler `ENCRYPTION_KEY` (+ `CORS_ALLOWED_ORIGIN`) dans le `docker-compose` et refuser le boot sans elles. ([A1](#a1), [S3](01-securite.md#s4))
2. Restreindre `{{env.*}}` à une allowlist (fuite de secrets de l'hôte). ([S11](01-securite.md#s11))
3. Gate admin sur `GET /settings/instance` (fuite de secrets SMTP). ([S14](01-securite.md#s14))
4. Bloquer par défaut l'égress vers les IP internes (SSRF connecteurs + webhook de notification). ([S1](01-securite.md#s1), [S15](01-securite.md#s15))
5. Vérifier la clé hôte SSH (SFTP) et proposer FTPS / TLS BDD (Mongo/Redis/PostgreSQL/MSSQL). ([S12](01-securite.md#s12), [S13](01-securite.md#s13), [S2](01-securite.md#s2), [S17](01-securite.md#s17))
6. Activer TLS + HSTS + CSP dans le déploiement de référence. ([S4](01-securite.md#s5), [A3](#a3))
7. Rate limiting sur `/login` et `/hooks`. ([S5](01-securite.md#s6))
8. Neutraliser la CSV injection (export moteur + audit) et le CRLF SMTP Gmail. ([S19](01-securite.md#s19), [S16](01-securite.md#s16))
9. Parser expression/regex une seule fois + partager le `reqwest::Client` (perf boucles chaudes). ([P8](03-performance.md#p8), [P13](03-performance.md#p13))
10. Refuser un `JWT_SECRET` par défaut/faible au démarrage en prod. ([A2](#a2))
11. `FOR UPDATE SKIP LOCKED` sur l'ordonnanceur avant tout scaling. ([A7](#a7))
