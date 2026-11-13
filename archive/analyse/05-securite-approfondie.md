# Sécurité — revue approfondie & adversariale (2026-07-20)

> Deuxième vague d'analyse, **posture adversariale** (chercher l'exploit, vérifier
> chaque hypothèse dans le code, écarter les faux positifs). Quatre axes : évasion de
> la sandbox WASM, isolation multi-tenant, authentification/jetons/cycle de vie,
> infrastructure/conteneurs/supply-chain. Complète [01-securite.md](01-securite.md).
> Les points de gravité élevée cités ici ont été revérifiés manuellement.

## Verdicts d'ensemble

- **Aucune évasion de la sandbox WASM** : le code JS/Python utilisateur ne peut ni lire le FS, ni ouvrir le réseau, ni lire l'environnement, ni exécuter de commandes (WASI sans `preopen`, linker invité minimal, mémoire wasm isolée). Solide.
- **Aucun IDOR credentials** via le contenu d'un template, **aucune fuite inter-organisation**, **algorithme JWT bien épinglé** (HS256), rotation de refresh atomique, `revoke_session`/`change_password` corrects. (Détails dans « faux positifs vérifiés » plus bas.)
- Les vrais problèmes : **un défaut de config critique** (secret JWT), **une escalade d'isolation intra-org via le partage de template**, et un ensemble de **durcissements infra + DoS** cohérents avec les constats précédents.

---

# A. Authentification, jetons, cycle de vie

## SA1 — Secret JWT par défaut faible = prise de contrôle totale
**Gravité : Critique** (relève [S8](01-securite.md#a2) au niveau Critique)

`jwt_secret` a pour défaut `"dev-only-change-me"` et l'API **démarre sans erreur** s'il
n'est pas défini ([config.rs:32](../integrateur-api/src/config.rs#L32)), sans aucun
garde-fou dans `main.rs`.

**Chaîne d'exploitation** : instance déployée hors Docker sans `JWT_SECRET` (le défaut
« marche ») → l'attaquant forge un access token HS256 avec `sub` = UUID d'un compte
admin, signé avec le secret public du code source → passe `jwt::verify`
([extractor.rs:34](../integrateur-api/src/auth/extractor.rs#L34)) → `is_admin` étant lu
en base d'après `sub`, il obtient l'**admin d'instance** (secrets OAuth, settings).
En Docker le compose impose `JWT_SECRET` (`:?`), donc ce vecteur ne vise que les
déploiements hors Docker — mais le risque est total quand il s'applique.

**Correctif** : fail-fast dans `AppConfig::from_env` — refuser l'absence ou la valeur
par défaut, imposer ≥ 32 octets aléatoires. Ne fournir aucun secret par défaut hors tests.

## SA2 — Refresh tokens sans détection de réutilisation ni invalidation de famille
**Gravité : Moyenne**

La rotation est atomique et correcte, mais le modèle « supprimer à l'usage » ne détecte
pas le **vol** ([auth.rs:124](../integrateur-api/src/handlers/auth.rs#L124)). Un token
exfiltré reste utilisable : l'attaquant tourne et garde une session active jusqu'à 7 j ;
quand la victime réutilise son ancien token elle est juste déconnectée, **sans alarme**,
la session de l'attaquant survivant.

**Correctif** : famille de tokens (`family_id`) ; sur présentation d'un token déjà
consommé, révoquer **toute la famille** + journaliser un événement de sécurité (OAuth 2.0 BCP).

## SA3 — Login : énumération de comptes par canal temporel + DoS Argon2
**Gravité : Moyenne**

Le message d'erreur est identique (bien), mais Argon2 n'est calculé **que si le compte
existe** ([auth.rs:97](../integrateur-api/src/handlers/auth.rs#L97)) : le **temps de
réponse** trahit l'existence de l'email. Et chaque tentative sur un compte existant
déclenche un Argon2 complet — sans rate limiting ([S5](01-securite.md#s6)), c'est aussi un DoS CPU.

**Correctif** : vérification Argon2 « leurre » à temps constant quand le compte est
absent ; rate limiting par IP + par compte.

## SA4 — Access token WebSocket debug transmis dans l'URL
**Gravité : Moyenne**

Le JWT passe en query string (`?access_token=…`, [debug.rs:20](../integrateur-api/src/handlers/debug.rs#L20))
car une WS ne porte pas d'en-tête `Authorization`. Il fuit donc dans les logs d'accès
(`TracingLogger`), les logs de proxy, l'historique navigateur et le référent.

**Correctif** : ticket WS éphémère à usage unique (échangé via un POST authentifié), ou
cookie `HttpOnly` / `Sec-WebSocket-Protocol` ; à défaut, exclure la query string des logs.

## SA5 — Cycle de vie de compte incomplet
**Gravité : Moyenne (fonctionnel + sécurité)**

Aucun endpoint de **réinitialisation de mot de passe**, de **vérification d'email**, ni
d'**invitation** (`routes.rs`). Conséquences : `register` crée un compte immédiatement
actif sur un email non prouvé (squat/usurpation d'affichage) ; un utilisateur ayant perdu
son mot de passe est verrouillé définitivement (récupération = édition SQL manuelle).

**Correctif** : vérification d'email (jeton haché à TTL court), flux de reset (jeton
opaque à usage unique, invalidation des sessions au reset, message anti-énumération).

## SA6 — Aucun amorçage d'admin d'instance
**Gravité : Faible (opérationnel + sécurité positive)**

`is_admin` (migration `20260703000002`) n'est **jamais écrit** par l'application (lu
uniquement dans oauth/settings). Positif : pas d'auto-escalade possible. Négatif : une
instance neuve n'a **aucun admin** → `settings/instance` et `oauth-providers`
inaccessibles sans `UPDATE` SQL manuel.

**Correctif** : mécanisme d'amorçage contrôlé (promotion du premier compte via variable
d'env explicite, ou commande d'admin) plutôt qu'une édition SQL non tracée.

## SA7 — Durcissements auth complémentaires
**Gravité : Faible**

- `oauth_states` **sans TTL réel** ([migration 20260707000001](../integrateur-api/migrations/20260707000001_oauth.sql)) : anti-rejeu OK (usage unique), mais un couple state+verifier intercepté reste valable sans limite de temps. → Ajouter `expires_at` + purge.
- Pas d'en-têtes de sécurité **côté API** (aucun `DefaultHeaders` dans `main.rs`) ni de `JsonConfig::limit` explicite (défaut Actix ~2 Mo).
- Access tokens non révoqués au changement de mot de passe (fenêtre 15 min) — `change_password` révoque bien les **sessions** ([users.rs:76](../integrateur-api/src/handlers/users.rs#L76)) mais pas les JWT en cours ([S8 initial](01-securite.md#s10)).

---

# B. Isolation multi-tenant

## SB1 — Escalade cross-workspace via le partage ACL de template
**Gravité : Moyenne à Élevée**

Partager un template (`template_permissions`) donne à un **non-membre du workspace
propriétaire** un accès de fait aux **données et credentials déchiffrés** des connexions
de ce workspace — alors que les endpoints de connexions sont, eux, gated en `Editor`/membre.

**Mécanisme** :
- `require_template` accorde `max(rôle_ws, rôle_ACL)` ([rbac.rs:206](../integrateur-api/src/rbac.rs#L206)) — l'ACL peut donner l'accès **initial** à un non-membre.
- `add_permission` n'exige que l'appartenance à l'**organisation** ([templates.rs:706](../integrateur-api/src/handlers/templates.rs#L706)) ; or un simple `member` d'org n'a aucun accès workspace.
- `execute`/`debug`/`resume` n'exigent que `WsRole::Editor` (atteignable par ACL).
- À l'exécution, les connexions sont résolues sur `ws_id = workspace du template`, pas de l'appelant : `resolve_template_connections` **déchiffre les credentials** du workspace propriétaire ([executor.rs:207](../integrateur-api/src/executor.rs#L207)).
- Le **debug renvoie l'input/output réel de chaque nœud** ([debug.rs:185](../integrateur-api/src/handlers/debug.rs#L185)) ; les logs contiennent les `data_preview` lisibles par un `viewer`.
- Amplification : les sous-pipelines (`pipeline/call`) appelés par le template sont aussi exposés, sans ACL dédiée.

**Scénario** : Alice, `member` d'org membre de `W_marketing` seulement. Un template
`Export-Paie` de `W_finance` lui est partagé en `editor` (accepté car même org). Elle
ouvre le debug → exfiltre les données de paie ligne par ligne, alors qu'elle ne peut même
pas **lister** les connexions de `W_finance`.

**Correctif** : dissocier l'accès *conception* (ACL, légitime pour un non-membre) de
l'accès *données/exécution* — exiger l'appartenance au workspace propriétaire pour
`execute`/`debug`/`resume` et la lecture des `data_preview` ; réserver l'ACL pure aux
opérations de structure (get/versions/export). Filtrer les événements `data` pour un
appelant dont l'accès vient uniquement de l'ACL.

## SB2 — Un « owner » ACL non-membre peut re-partager (propagation)
**Gravité : Faible**

`add_permission`/`change_permission` n'exigent que `require_template(Admin)`, or l'ACL
`owner` mappe sur `Admin` ([rbac.rs:191](../integrateur-api/src/rbac.rs#L191)). Un
non-membre à qui on a donné `owner` peut donc **re-partager** le template (et l'accès aux
données de [SB1](#sb1)) à d'autres membres de l'org, sans admin du workspace.

**Correctif** : réserver la gestion de l'ACL aux admins **du workspace** (`require_ws(Admin)`),
jamais au rôle ACL.

## SB3 — Fuite inter-tenant du `DATA_DIR` via le gRPC non authentifié
**Gravité : Moyenne à Élevée** (dépend de l'exposition — voir [SC1](#sc1))

Via un canal gRPC direct (sans auth), un `connector/file_read` lit **n'importe quel
fichier sous `DATA_DIR`** — les `plugin.wasm`, checkpoints et fichiers de **tous les
workspaces** — car `DATA_DIR` est un volume unique partagé (voir [SC5](#sc5)) sans
cloisonnement par tenant. Fuite de confidentialité inter-tenant.

**Correctif** : cf. [SC1](#sc1) (auth gRPC) et [SC5](#sc5) (cloisonnement du volume).

---

# C. Sandbox WASM, DoS moteur & infra

## SC1 — gRPC du moteur sans authentification (le pivot)
**Gravité : Élevée** (Critique si `:50051` est publié) — approfondit [S6](01-securite.md#s7)

Le service `EngineService` n'a **aucune** authentification
([grpc.rs](../integrateur-engine/src/grpc.rs), `ENGINE_HOST=0.0.0.0` [config.rs:20](../integrateur-engine/src/config.rs#L20)).
Quiconque atteint `:50051` peut : choisir les limites (contourne quotas/RBAC de l'API),
injecter `plugins`/`connections` arbitraires, et déclencher les **connecteurs non
sandboxés** — `file_read` (fuite `DATA_DIR` inter-tenant, [SB3](#sb3)), `http_request`
(SSRF), connexions BDD sortantes. **Atténuation** : `:50051` n'est pas publié par le
compose (réseau Docker interne). Vecteurs résiduels : conteneur voisin compromis, SSRF
depuis l'API, réseau interne plat.

**Correctif** : mTLS ou jeton partagé vérifié par un intercepteur tonic ; borner
`ENGINE_HOST` à l'interne ; ne jamais publier `:50051`.

## SC2 — Quotas d'exécution non bornés côté haut (DoS)
**Gravité : Moyenne**

`max_parallel_branches` est accepté sans plafond ([grpc.rs:37](../integrateur-engine/src/grpc.rs#L37))
et `max_memory_mb` monte à 4 Go/instance ([scripts.rs:183](../integrateur-engine/src/scripts.rs#L183)).
Via le gRPC direct ([SC1](#sc1)) ou un template à nombreux nœuds script, parallélisme
élevé × ~4 Go × code allouant réellement → OOM du moteur multi-tenant.

**Correctif** : plafonner `max_parallel_branches` (p. ex. ≤ 64) et abaisser le plafond
mémoire dur par instance dans `build_options`/`execute_wasi`.

## SC3 — Pas de deadline mur : le fuel ne compte pas les blocages hôte
**Gravité : Moyenne**

Le fuel borne les **instructions wasm**, pas le temps passé dans un appel WASI bloquant
(`poll_oneoff`/sleep, [scripts.rs:194](../integrateur-engine/src/scripts.rs#L194)). Un
plugin WASM (binaire contrôlé par l'installeur) peut dormir arbitrairement **sans épuiser
le fuel**, monopolisant un thread `spawn_blocking` ; le `tokio::time::timeout` de
l'orchestrateur abandonne le *future* mais **n'annule pas le thread**. Combiné à [SC2](#sc2),
épuisement du pool de threads + RAM. `max_execution_time_s` est en plus contrôlable par le client.

**Correctif** : **epoch deadline** Wasmtime (`increment_epoch` + `set_epoch_deadline`) en
plus du fuel (interrompt aussi les blocages hôte) ; plafonner `max_execution_time_s` côté moteur.

## SC4 — Horloge/aléa hôte exposés malgré un commentaire contraire
**Gravité : Faible**

`p1::add_to_linker_sync` lie `clock_time_get`/`random_get` alimentés par l'horloge/RNG
réels, alors que les commentaires ([scripts.rs:5](../integrateur-engine/src/scripts.rs#L5),
guests/js) affirment « pas d'horloge hôte ». Pas une évasion — un canal temporel + du
non-déterminisme, et un **commentaire trompeur** pour de futurs audits.

**Correctif** : injecter horloge/RNG déterministes si le déterminisme est voulu, sinon
corriger les commentaires.

## SC5 — Volume `app-data` partagé api ↔ engine, sans cloisonnement tenant
**Gravité : Moyenne**

`app-data:/data` est monté en lecture-écriture par `api` **et** `engine`
([docker-compose.yml:27](../integrateur-deploy/docker-compose.yml#L27), `:42`). Le moteur,
qui exécute du code utilisateur + connecteurs fichiers, peut lire/écrire **tout** `/data`
(tous projets/tenants). Base de [SB3](#sb3).

**Correctif** : séparer les volumes ou monter en lecture seule côté moteur ce qui n'a pas
à être écrit ; isoler par sous-répertoire + permissions ; idéalement, passer les données
par gRPC plutôt que par volume partagé.

## SC6 — Conteneurs exécutés en root
**Gravité : Élevée** — **vérifié**

Aucune image de runtime ne déclare de `USER` ([integrateur-api/Dockerfile:14](../integrateur-api/Dockerfile#L14),
[integrateur-engine/Dockerfile:17](../integrateur-engine/Dockerfile#L17), frontend). Les
process tournent en `root` (UID 0). Le moteur exécutant du code non fiable + de nombreux
connecteurs natifs, toute faille de connecteur donne un root conteneur, facilitant
l'escalade vers l'hôte.

**Correctif** : `USER` non privilégié dédié dans chaque image + `cap_drop: [ALL]`,
`security_opt: [no-new-privileges:true]`, `read_only: true` dans le compose.

## SC7 — CSP désactivée dans la webview Tauri
**Gravité : Élevée** — **vérifié**

`"security": { "csp": null }` ([tauri.conf.json:25](../integrateur-frontend/src-tauri/tauri.conf.json#L25)) :
réglage le moins sûr. Un XSS dans le SPA s'exécute sans restriction dans le contexte Tauri.
**Bon point** : `capabilities/default.json` n'accorde que `core:default` (aucune capacité
`fs`/`shell`/`http`/`process`) → surface d'API minimale, ce qui limite l'impact.

**Correctif** : CSP restrictive (`default-src 'self'; connect-src 'self' <api>; …`) via
l'injection de nonces de Tauri.

## SC8 — Secrets & fichiers versionnés
**Gravité : Moyenne** — _partiellement à confirmer (git indisponible pendant l'audit)_

- **Pas de `.gitignore` racine** ; les logs de la racine (`check.log`, `front-*.log`, `.local-logs/`, `.local-data/logs/*.jsonl`) sont **très probablement suivis** (le statut git initial « clean » malgré leur présence l'indique fortement — à confirmer par `git ls-files -- '*.log' '.local-data/*'`).
- Les `.local-data/logs/*.jsonl` contiennent des **aperçus de données réelles** (`data_preview`) → fuite si les jobs traitent des données sensibles, et divulgation de chemins/versions dans les logs de build.
- **Positif** : aucun secret réel trouvé dans les fichiers versionnés ; les `.env` des sous-repos sont bien ignorés.

**Correctif** : `.gitignore` racine (`*.log`, `.local-logs/`, `.local-data/`, `.env`),
`git rm --cached` des fichiers déjà suivis, purge d'historique si nécessaire ; côté produit,
tronquer/désactiver `data_preview` hors mode debug.

## SC9 — Durcissements infra & supply-chain (Faible/Moyen)
- **Pas de `.dockerignore`** ; `frontend/Dockerfile` fait `COPY . .` → `.env`/`.git` dans les couches de build. (Moyen)
- **Aucune limite CPU/mémoire** dans le compose → un script utilisateur peut épuiser l'hôte (DoS de toute la stack). (Moyen)
- **`serde_yaml` déprécié/non maintenu** ([engine Cargo.toml](../integrateur-engine/Cargo.toml)) → migrer vers `serde_yml`. (Moyen)
- **Double pile TLS** : `native-tls` (OpenSSL) côté moteur alors que le reste est `rustls` → double surface CVE + politique de validation incohérente. Unifier sur rustls, réduire les connecteurs par features. Mettre `cargo audit`/`cargo deny` en CI. (Moyen)
- **CI** : actions tierces non épinglées par SHA (`@stable`, `@v0`) et **aucun bloc `permissions:`** (GITHUB_TOKEN trop large). (Moyen)
- Images de base sur tags flottants (non épinglées par digest), healthchecks absents (sauf `db`), secrets via variables d'env (visibles par `docker inspect`), `icon_svg` de plugin stocké sans assainissement (XSS stocké potentiel, réservé aux admins), binaires desktop non signés. (Faible)

---

## Faux positifs vérifiés (rassurant)

- **Évasion de sandbox WASM** : impossible — WASI sans `preopen` (pas de FS), linker invité sans sockets (pas de réseau), pas d'`envs` (pas d'environnement), mémoire wasm isolée, trap capturée. `require('fs')`/`import os` inertes.
- **IDOR credentials via le contenu d'un template** : non — `resolve_template_connections` lie `WHERE workspace_id = $1 AND id = ANY($2)` puis exige `len == wanted` ([executor.rs:235](../integrateur-api/src/executor.rs#L235)). Un id d'un autre workspace ne résout jamais.
- **Copie/export** : aucun credential copié (les secrets vivent dans `credentials_encrypted`, jamais dans `content`) ; l'export ne contient pas de secrets.
- **Sous-pipelines/plugins cross-workspace** : bornés (`workspace_id = $1`).
- **Partage ACL cross-organisation** : impossible (jointure exigeant l'appartenance à l'org).
- **JWT** : algorithme épinglé HS256 (`Validation::default` en jsonwebtoken 9 → alg=none/RS256 rejetés avant vérif de signature), `exp` validé.
- **Rotation refresh** : `DELETE … RETURNING` atomique, pas de double émission concurrente.
- **`revoke_session`** : scopé `AND user_id = $2`, pas d'IDOR. **Email** non modifiable par aucun endpoint. **`change_password`** exige le mot de passe actuel + révoque les sessions.
- **Callback OAuth** : pas d'open redirect (`frontend_url` fixe + chemin constant), `state` lié à `user_id`+`workspace_id`. Login OAuth utilisateur = 501 (pas d'auto-provisioning aujourd'hui).
- **Réseau Docker** : seul nginx publie `:80` ; api/engine/db non exposés sur l'hôte.
- **Supply-chain** : sources officielles uniquement, lockfiles partout, pas de `postinstall` npm, primitives crypto saines (argon2/aes-gcm/jsonwebtoken/wasmtime 46).

---

## Synthèse priorisée (volet approfondi)

| # | Finding | Gravité |
|---|---------|---------|
| SA1 | Secret JWT par défaut → prise de contrôle admin | **Critique** |
| SB1 | Escalade cross-workspace via partage ACL de template | Élevée |
| SC1 | gRPC moteur sans auth (+ fuite `DATA_DIR` inter-tenant SB3) | Élevée |
| SC6 | Conteneurs en root | Élevée |
| SC7 | CSP désactivée dans Tauri | Élevée |
| SA2/SA3/SA4/SA5 | Refresh reuse, énumération temporelle+DoS Argon2, token WS en URL, cycle de vie | Moyenne |
| SB2/SC2/SC3/SC5/SC8 | Re-partage ACL, quotas non bornés, deadline mur, volume partagé, logs versionnés | Moyenne |
| SA6/SA7/SC4/SC9 | Amorçage admin, durcissements auth/infra/supply-chain | Faible |
