# Analyse du projet — Intégrateur de données

> Analyse réalisée le **2026-07-20**.
> Périmètre : `integrateur-api` (backend Actix/Rust), `integrateur-engine` (moteur WASM/gRPC), `integrateur-frontend` (SvelteKit), `integrateur-deploy` (Docker).

## Comment lire cette analyse

| Fichier | Domaine |
|---------|---------|
| [01-securite.md](01-securite.md) | Failles et durcissement (auth, chiffrement, SSRF, TLS, sandbox…) |
| [05-securite-approfondie.md](05-securite-approfondie.md) | **Revue adversariale** : évasion sandbox, isolation multi-tenant, jetons, infra/supply-chain |
| [02-fonctionnalite-ux.md](02-fonctionnalite-ux.md) | Simplicité d'usage, parcours, fonctionnalités manquantes |
| [06-fonctionnalites-evolution.md](06-fonctionnalites-evolution.md) | **Vision produit** : améliorer l'existant + fonctionnalités à ajouter avant PROD |
| [07-vision-strategique.md](07-vision-strategique.md) | **Cap stratégique** : la catégorie à posséder, grands paris, fossé défensif, graines à planter |
| [08-feuille-de-route.md](08-feuille-de-route.md) | **Feuille de route** A→B→D : phases, jalons, dépendances, existant vs à construire |
| [09-outils-complementaires.md](09-outils-complementaires.md) | **Outils adjacents** : Data Store, formulaires, logs avancés, générateur PDF… (idéation filtrée) |
| [10-strategie-de-tests.md](10-strategie-de-tests.md) | **Stratégie de tests** : couvrir un maximum de combinaisons sans explosion (property/pairwise/fuzz/métamorphique) |
| [11-plan-tests-api.md](11-plan-tests-api.md) | **Plan de tests API** : auth/sécurité/RBAC + handlers/données (cas [U]/[DB]/[gRPC], non-régressions) |
| [12-plan-tests-moteur.md](12-plan-tests-moteur.md) | **Plan de tests moteur** : cœur/transfo (property/métamorphique/fuzz) + connecteurs/scripts/sandbox/gRPC |
| [13-plan-tests-frontend.md](13-plan-tests-frontend.md) | **Plan de tests frontend** : unitaire Vitest + composant + E2E Playwright + a11y |
| [14-ux-disposition.md](14-ux-disposition.md) | **UX / mise en page** : pourquoi la disposition paraît maladroite + système à mettre en place |
| [03-performance.md](03-performance.md) | Débit, mémoire, connexions, front |
| [04-autres.md](04-autres.md) | Déploiement, config, tests, dette, conformité |

## Méthode & couverture (à lire)

L'analyse s'appuie sur une **lecture ciblée du code source** des chemins les plus
sensibles, complétée par une **revue approfondie multi-agents** (2026-07-20) couvrant
les fichiers non lus au premier passage : cœur du moteur (`expr`, `template`, `vars`,
`transform`, `parsers`, `nodes`, `orchestrator`, `checkpoint`), tous les connecteurs
restants, et tous les handlers API + migrations SQL. Les sections « Compléments » de
chaque fichier regroupent ces constats. Les points marqués _« à confirmer »_ restent à
vérifier. Aucun fichier du projet n'a été modifié en dehors de ce dossier.

## Synthèse — l'essentiel

**Le socle est de bonne qualité.** Le code est soigné, commenté, testé, et les
fondamentaux de sécurité sont bien traités : Argon2 pour les mots de passe,
AES-256-GCM pour les secrets, refresh tokens hachés + rotation, RBAC cohérent,
requêtes SQL paramétrées, sandbox WASM sérieuse (fuel CPU + limite mémoire + WASI
restreint), et sandbox fichiers anti-traversée. C'est un vrai point fort.

**Les risques principaux sont à la périphérie** (réseau, connecteurs, déploiement)
plutôt que dans le cœur applicatif :

### Top priorités

> Mise à jour après la **revue de sécurité approfondie** (voir
> [05-securite-approfondie.md](05-securite-approfondie.md)) : une faille **Critique**
> ajoutée en tête, une escalade d'isolation multi-tenant, et plusieurs points infra
> élevés. La revue a aussi **confirmé l'absence** d'évasion de sandbox WASM, d'IDOR
> credentials, de fuite inter-organisation, et le bon épinglage de l'algorithme JWT.

| # | Sujet | Gravité | Où |
|---|-------|---------|-----|
| 0 | **Secret JWT par défaut** (`dev-only-change-me`) → forge d'un token admin, prise de contrôle d'instance | **Critique** | [SA1](05-securite-approfondie.md#sa1) |
| 1 | **SSRF** : connecteurs HTTP/BDD **et webhook de notification** sans filtrage des adresses internes | Élevée | [S1](01-securite.md#s1) · [S15](01-securite.md#s15) |
| 2 | **`{{env.*}}` sans allowlist** → un template lit les secrets d'environnement du moteur | Élevée | [S11](01-securite.md#s11) |
| 3 | **`ENCRYPTION_KEY` absente du `docker-compose`** → connexions cassées en prod par défaut | Élevée | [A1](04-autres.md#a1) |
| 4 | **`GET /settings/instance` sans gate admin** → fuite de secrets SMTP | Élevée | [S14](01-securite.md#s14) |
| 5 | **SFTP clé hôte non vérifiée** + **FTP en clair** (MITM) | Élevée | [S12](01-securite.md#s12) · [S13](01-securite.md#s13) |
| 6 | **CORS permissif** + **TLS/HSTS/CSP désactivés** par défaut | Élevée | [S3](01-securite.md#s4) · [S4](01-securite.md#s5) |
| 7 | **TLS désactivé** vers les BDD (`NoTls`, `trust_cert`, Mongo/Redis) | Élevée | [S2](01-securite.md#s2) · [S17](01-securite.md#s17) |
| 8 | **Pas de rate limiting** (login, webhooks) · **gRPC moteur sans auth** | Moyenne | [S5](01-securite.md#s6) · [S6](01-securite.md#s7) |
| 9 | **Traitement 100 % en mémoire** + limites mémoire non appliquées au pipeline natif | Moyenne | [P3](03-performance.md#p3) · [S21](01-securite.md#s21) |
| 10 | **Perf boucles chaudes** : expression/regex re-parsées par ligne, clones de batches, client HTTP recréé + N+1 | Moyenne | [P8](03-performance.md#p8) · [P9](03-performance.md#p9) · [P13](03-performance.md#p13) |
| 11 | **CSV injection** (export moteur + audit) · **CRLF SMTP** Gmail · **refresh token en `localStorage`** | Moyenne | [S19](01-securite.md#s19) · [S16](01-securite.md#s16) · [S7](01-securite.md#s9) |
| 12 | **Escalade cross-workspace** via partage ACL de template (accès données/credentials) | Élevée | [SB1](05-securite-approfondie.md#sb1) |
| 13 | **Conteneurs en root** · **CSP Tauri désactivée** · **volume `DATA_DIR` partagé** inter-tenant | Élevée | [SC6](05-securite-approfondie.md#sc6) · [SC7](05-securite-approfondie.md#sc7) · [SC5](05-securite-approfondie.md#sc5) |
| 14 | **Refresh token sans détection de réutilisation** · énumération temporelle login · token WS en URL | Moyenne | [SA2](05-securite-approfondie.md#sa2) · [SA3](05-securite-approfondie.md#sa3) · [SA4](05-securite-approfondie.md#sa4) |

**Confirmé sûr par la revue** : aucun IDOR, aucune injection SQL, aucune élévation de
privilège dans les handlers ; posture d'index SQL solide ; sandbox WASM et évaluateur
d'expressions sans exécution de code arbitraire.

### Fonctionnalité / UX

L'outil est déjà **agréable pour un utilisateur pressé** : onboarding court,
test de connexion et introspection de schéma, import/export/copie de templates,
palette de commandes, états vides explicites. Les pistes d'amélioration portent
surtout sur l'**auto-configuration** (valeurs par défaut, premier workflow guidé,
templates prêts à l'emploi mis en avant). Voir [02-fonctionnalite-ux.md](02-fonctionnalite-ux.md).
