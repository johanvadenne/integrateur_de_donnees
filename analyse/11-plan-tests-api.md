# Plan de tests exhaustif — API (`integrateur-api`)

> Catalogue de cas de test pour l'intégration continue, **ancré sur le code réel**.
> Complète la [stratégie de tests](10-strategie-de-tests.md) (le « comment ») par le
> « quoi », module par module. Voir aussi le plan [moteur](12-plan-tests-moteur.md) et
> [frontend](13-plan-tests-frontend.md).

## Conventions & harnais

Type de test :
- **[U]** unitaire pur (ni DB ni moteur).
- **[DB]** intégration Postgres (`TEST_DATABASE_URL` + `sqlx::migrate!`) — c'est le cas de **presque tous les handlers** car le garde RBAC exécute une requête SQL avant toute validation. Sans la variable, ces tests doivent être *skippés* proprement (patron `full_auth_flow`/`entities_flow.rs`), pas échouer.
- **[gRPC]** nécessite le moteur (mock tonic recommandé, ou réel via `ENGINE_E2E_URL`).
- **[SEC]** cas sécurité / non-régression d'une faille identifiée.

Harnais : `actix_web::test::init_service` + `App::new().app_data(Data::new(AppState{...})).configure(routes::configure)` (macros `test_app!`/`call!`, `test_config()`, clé AES `TEST_KEY`). Harnais **timing** pour l'énumération (médiane/quantiles sur N≥1000 échantillons). **Mock OAuth** (`wiremock`/`httpmock`) — ⚠️ `oauth::post_token` tape les `token_url` en dur → rendre l'URL injectable pour tester `exchange_code`/`refresh`/`ensure_fresh`. Client **WebSocket** (`awc`) pour `debug_ws`.

Faits structurants (à réutiliser partout) :
- Non-membre → **404** (jamais 403) : `require_org`/`require_ws`/`require_template` masquent l'existence. Rôle présent mais insuffisant → **403**.
- `ws_role = max(rôle explicite, admin implicite si owner/admin de l'org parente)`.
- `require_template = max(rôle workspace, rôle ACL)` → **ACL additive** (peut donner accès à un non-membre du ws) : cœur des tests d'escalade cross-workspace.

---

# Partie A — Authentification, sécurité & RBAC

## `config.rs` — `AppConfig::from_env`
- **[U]** Nominal : parse `port`/`db_max_connections` ; défauts (host `0.0.0.0`, port 8080, `jwt_secret="dev-only-change-me"`, `encryption_key=None`).
- **[U]** Négatif : `API_PORT=abc`, `DB_MAX_CONNECTIONS=xx` → `Err` ; limites `API_PORT=0/65536`.
- 🔴 **[U][SEC] non-régression secret JWT** : échoue si, en contexte prod, `jwt_secret == "dev-only-change-me"` (reste rouge tant qu'aucune garde fail-fast n'existe).
- 🔴 **[U][SEC]** : `encryption_key` absente en prod ; `jwt_secret` trop court/vide accepté aujourd'hui (documente le gap).

## `auth/jwt.rs`
### `issue`
- **[U]** round-trip issue→verify (`sub`/`email` conservés) ; `exp-iat == 900s`, `iat≈now` ; email vide/long/unicode ; secret vide.
### `verify`
- **[U]** token valide accepté ; mauvais secret / non-JWT / 2 segments / base64 corrompu / header non-JSON → `Unauthorized`.
- **[U]** expiration : `exp=now-10s` rejeté ; `exp=now-30s` accepté (documente le leeway 60s) ; sans `exp` rejeté ; `sub` non-UUID rejeté.
- 🔴 **[U][SEC] confusion d'algorithme** : `alg=none` (header forgé + signature vide) → rejeté ; `alg=RS256`/`HS512` → rejeté ; token HMAC signé mais header `RS256` → rejeté (pas de traitement en clé publique).
- **[U][SEC]** : expiré/malformé/mauvaise signature renvoient **tous** exactement `Unauthorized` (pas d'oracle) ; `iss`/`aud` non validés (documente la surface à durcir).

## `auth/password.rs`
- **[U]** `hash` : PHC argon2, sel aléatoire (2 hash ≠) ; mot de passe vide/long/unicode sans panique.
- **[U]** `verify` : bon→true, mauvais→false ; `stored_hash` vide/non-PHC/tronqué → false (pas de panique) ; sensible aux octets (pas de normalisation unicode).
- **[U]** `validate_strength` : 10 chars + lettre + chiffre OK ; 9 chars → err ; que lettres / que chiffres → err ; 10 code points unicode ; chiffre non-ASCII (`٤`) → considéré sans chiffre (règle ASCII-only) ; espaces+chiffre → rejeté.

## `auth/tokens.rs`
- **[U]** `generate` : 2 appels ≠, 64 hex chars, pas de collision sur N (≈244 bits).
- **[U]** `hash` : stable, hex 64 ; conformité au vecteur SHA-256 connu ; effet avalanche (1 bit → hash très différent).

## `auth/extractor.rs` — `AuthUser`
- **[U]** `Bearer <valide>` → `AuthUser` ; header absent / sans `Bearer ` / token vide/invalide/expiré → `Unauthorized`.
- **[U]** casse `bearer ` rejetée ; octets non-UTF8 → `Unauthorized` ; double espace `Bearer  x` rejeté ; `AppState` manquant → `Internal`.
- **[DB]** sur route protégée (`/api/users/me`) : 200 avec token / 401 sans.

## `handlers/auth.rs`
### `normalize_email`
- **[U]** `"  A@B.Fr "` → `"a@b.fr"` ; sans `@` / deux `@` / domaine sans point / len<5 → 400 ; `"a@b.c"` (5) OK.
### `register`
- **[DB]** email neuf + mdp fort → 201, jetons + user **sans** `password_hash`, crée `users`+`session`+`login_logs=success`.
- **[DB]** `display_name` omis → dérivé ; fourni → trimé. Email déjà pris → 409 (pas de 2e session). Mdp faible → 400 (aucun user créé). Email invalide / JSON malformé → 400. db=None → 503.
- 🔴 **[DB][SEC]** casse/espaces email → un seul compte ; réponse ne contient jamais `password_hash` ; **non-régression rate limiting** : N inscriptions rapides → aucun 429.
### `login`
- **[DB]** OK → 200 + jetons + `login_logs=success` ; bon email/mauvais mdp → 401 + `login_logs=failure` (user_id renseigné) ; email inexistant → 401 identique (user_id NULL) ; compte OAuth-only → 401 (verify jamais appelé).
- 🔴 **[DB][SEC] anti-énumération (messages)** : email inexistant vs mauvais mdp → statut ET corps **identiques**.
- 🔴 **[DB][SEC] non-régression énumération temporelle** : comparer statistiquement le **temps** email-inexistant vs email-existant+mauvais-mdp (argon2 seulement si user existe → side-channel) — rouge tant qu'un hash factice n'est pas systématiquement vérifié.
- 🔴 **[DB][SEC] non-régression rate limiting** : K tentatives ratées → aucun lockout/429. `ip`/`user_agent` journalisés.
### `refresh`
- **[DB]** refresh valide → nouveau refresh ≠ ancien (rotation), ancienne session supprimée.
- 🔴 **[DB][SEC] rejeu d'un refresh consommé** → 401. Inconnu/expiré/user supprimé → 401. Corps sans token → 400 ; db=None → 503.
- 🔴 **[DB][SEC] non-régression détection de réutilisation** : voler R, l'user tourne R→R', rejeu de R → devrait révoquer **toute la famille** (rouge tant que non implémenté).
- 🔴 **[DB][concurrence]** : deux `refresh` simultanés même token → **exactement un** réussit (DELETE…RETURNING atomique) ; deux tokens distincts du même user → les deux réussissent.
### `logout`
- **[DB]** refresh valide → 204, session supprimée ; refresh inconnu → 204 quand même (idempotent, pas d'oracle) ; n'exige pas de JWT (documenté) ; corps invalide → 400.
### `oauth_login` (stub)
- **[U]** `google/github/microsoft` → 501 ; provider inconnu / casse → 404.

## `rbac.rs`
- **[U]** ordre des rôles ; `parse`/`as_str` round-trip + inconnu→None ; casse/espaces/vide → None.
- **[U]** `slugify` : minuscules+tirets+suffixe ; symboles→`sans-nom` ; unicode ; 2 appels → slugs ≠.
- **[DB]** `require_org` — **matrice** `min∈{Member,Admin,Owner}` × rôle∈{absent,member,admin,owner} : non-membre→404, insuffisant→403, suffisant→Ok.
- **[DB]** `ws_role`/`require_ws` : membership explicite ; **admin implicite** owner/admin d'org sans ligne ws ; member d'org sans ws → None ; `max(explicite, implicite)` ; workspace d'une autre org → None ; matrice `min∈{Viewer,Editor,Admin}`.
- **[DB]** `ws_of_project`/`ws_of_template` : inexistant → 404 ; template soft-deleted → 404.
- **[U/DB]** `require_template` (**additivité critique**) : `max(ws, ACL)` ; non-membre + ACL viewer → Viewer ; admin ws + ACL viewer → Admin ; ni l'un ni l'autre → 404 ; effectif < min → 403.

## `crypto.rs`
- **[U]** `cipher` : clé hex 64 OK ; None→Internal ; hex impair / non-hex / longueur ≠ 32 → err ; 63/65 chars, majuscules.
- **[U][SEC]** `encrypt`/`decrypt` : round-trip ; nonces ≠ ; clé erronée → err (tag GCM) ; flip d'octet tag/ciphertext/nonce → err ; `data.len()<=12` → err « tronquées » ; plaintext vide/1 Mo/binaire OK ; 2 chiffrements du même clair → sorties ≠ (IND-CPA).

## `oauth.rs`
- **[U]** `provider`/`AVAILABLE` : chaque nom connu → Some (endpoints/flags) ; inconnu/casse → None ; chaque `AVAILABLE` résolu.
- **[U]** `redirect_uri` `{base}/api/oauth/{provider}/callback` (trim slash).
- **[U][SEC]** PKCE : `pkce_challenge` = vecteur RFC 7636 ; verifier 43 chars URL-safe ; unicité state/verifier ; challenge = base64url(SHA-256(verifier)) sans padding.
- **[U][SEC]** `authorization_url` : contient `client_id/redirect_uri/response_type/scope/state` + extra params ; PKCE → `code_challenge`+`S256` sinon absents ; encodage correct (pas d'injection de paramètre).
- **[mock]** `post_token`/`exchange_code`/`refresh` : échange OK ; non-2xx → BadRequest (corps tronqué 300) ; JSON illisible → Internal ; injoignable → Engine ; Reddit basic_auth en header (pas dans le form) ; User-Agent envoyé ; `code_verifier` seulement si fourni.
- **[DB]** `provider_config` : configuré+activé → (client_id, secret déchiffré) ; absent → BadRequest ; désactivé → BadRequest ; secret NULL → vide ; clé absente/mauvaise → Internal.
- **[DB+mock]** `ensure_fresh` : token valide → inchangé, aucun appel ; expiré+refresh → rafraîchit, ré-chiffre, met à jour la connexion ; non-OAuth → inchangé ; expiré sans refresh → inchangé ; credentials réécrites **chiffrées**.

## `handlers/oauth.rs`
- **[DB]** `start` : editor+ → 200 `{authorization_url}` + insert `oauth_states` ; viewer→403, non-membre→404 ; provider inconnu→404, non configuré→400 ; `name` vide→400 ; scopes défaut.
- 🔴 **[DB][SEC]** PKCE conditionnel (verifier stocké + challenge pour google/microsoft ; absent sinon) ; `state` aléatoire/unique == stocké.
- **[DB+mock]** `callback`/`handle_callback` : state+code valides → échange, upsert connexion chiffrée, audit `oauth_connect`, **302** vers `{frontend}/admin/connections?oauth=connected`.
- 🔴 **[DB][SEC] state anti-rejeu** : consommé (DELETE…RETURNING) ; rejeu → 302 `oauth=error`. State manquant/code manquant/`error=access_denied` → 302 error. Mismatch provider → non consommé.
- 🔴 **[DB][SEC] pas d'open redirect** : quelles que soient les valeurs (URL/`javascript:` injectées), redirection **toujours** vers `config.frontend_url` (host fixe), params URL-encodés ; `callback` renvoie **toujours 302** (jamais 400/500 direct).
- **[DB+mock]** PKCE transmis ; idempotence `ON CONFLICT (workspace_id,name)` ; credentials illisibles sans clé ; user supprimé (`created_by=NULL`).
- 🔴 **[DB][SEC] non-régression TTL state** : la consommation ne filtre pas `created_at` → un state ancien reste acceptable (gap à durcir).
- **[DB]** `list_providers` : admin instance → liste **sans** secret (`has_secret:bool`) ; non-admin→403. `put_provider` : admin → upsert, secret chiffré ; secret omis → COALESCE conserve ; non supporté/client_id vide → 400 ; secret + clé absente → 500.

## `handlers/users.rs`
- **[DB]** `me` : `UserPublic` sans `password_hash` ; user supprimé → 401.
- **[DB]** `update_me` : COALESCE partiel, `display_name` trimé ; `locale∉{fr,en}`/`theme∉{light,dark}` → 400 ; email/is_admin/hash non modifiables.
- **[DB]** `change_password` : mauvais current → 401 (hash+sessions inchangés) ; OAuth-only → 400 ; new faible → 400 ; succès → 204 + **révocation de toutes les sessions** (transaction) ; nouveau hash ≠ ancien (sel).
- **[DB]** `sessions` : seulement les siennes, non expirées, `created_at DESC` ; pas de `refresh_token_hash`.
- 🔴 **[DB][SEC] IDOR `revoke_session`** : session d'autrui → 404 (`AND user_id=$2`) ; inexistant → 404 ; id non-UUID → 400.

## `handlers/settings.rs`
- 🔴 **[DB][SEC] non-régression `get_instance`** : `_user: AuthUser` **sans** `require_instance_admin` → un non-admin obtient 200 et lit **toutes** les clés (dont secrets SMTP `smtp_password`/`smtp_user`). Rouge tant que la garde/filtrage n'est pas ajouté.
- **[DB]** `put_instance` : admin → upsert clés connues ; non-admin → 403 ; clé inconnue → 400 ; `null` → 400 ; transaction (rollback si une clé invalide).
- **[DB]** `get/put_workspace|project|pipeline` : RBAC par niveau (GET viewer+, PUT admin/editor) ; merge instance→ws→projet→pipeline ; `null` supprime la surcharge ; clé inconnue → 400 ; `apply_overrides` `table`/`scope_col` = constantes internes (pas d'injection).

## `handlers/debug.rs` — `debug_ws`
- **[DB+WS+mock]** token valide + editor+ → upgrade 101, flux relayé ; token invalide/absent → 401 ; viewer/non-membre/ACL insuffisante → 403 ; query sans `access_token` → 400 ; db=None → 500.
- 🔴 **[DB][SEC] non-régression token WS en URL** : JWT en query string → fuite logs/proxy/referer ; exiger ticket éphémère/sous-protocole (rouge/annoté jusqu'à durcissement).
- **[WS]** 1er message non-JSON → `default()` ; Ping→Pong ; `stop` → ferme le flux gRPC.

## `errors.rs`
- **[U]** chaque variante → bon status + error_code (404/400/401/403/409/501/503/500).
- **[U][SEC]** `Database`/`Internal` masqués (« erreur interne ») ; `Engine` expose son message (documenter) ; `Unauthorized`/`Forbidden` messages génériques constants.

## `audit.rs` (module) & `middleware.rs`
- **[DB]** `record` insère (workspace/user/resource nullables, `details` JSON arbitraire) ; **best-effort** : échec d'insertion ne fait jamais échouer l'appelant.
- **[U/intégration]** `cors` : origine configurée → stricte (`supports_credentials`, `max_age=3600`) ; None → `permissive()` ; 🔴 **[SEC]** documenter le risque permissif si `CORS_ALLOWED_ORIGIN` non défini ; preflight OPTIONS.

---

# Partie B — Handlers métier & données

## `repository.rs` — pagination
- **[U]** `PageParams::clamped` : `page=1,per_page=20`→(20,0) ; `page=3,per_page=50`→(50,100) ; `page=0`/`per_page=0` → clampés à 1 ; `per_page=10000` → clampé à **100** ; `per_page=-1` rejeté à la désérialisation (400) ; `u32_forgiving` accepte `"100"`/`100`, refuse `"abc"`/`>u32::MAX` ; `Page::new` recopie les valeurs **clampées** + `total`.

## `handlers/users.rs` / `rbac.rs` — voir Partie A (couverts).

## `handlers/orgs.rs`
- **[DB]** `create` : org + créateur `owner` (transaction), slug généré ; `name` vide → 400 ; slugs distincts.
- **[DB]** `list` : seulement les orgs de l'appelant + son rôle ; isolation. `get` : membre→200, non-membre→404.
- **[DB]** `update` : member→403, admin/owner→OK ; logo (`data:image/` requis, ≤500 000 octets, `""`→NULL). `delete` : owner seul ; **garde-fou** org avec ≥1 workspace → 409 ; vide → 204.
- **[DB]** `members` : membre→liste, non-membre→404.
- **[DB/U]** `add_member` : admin+ ; `parse_grantable_role` refuse `owner`/inconnu ; email inexistant→404 ; email normalisé ; déjà membre→409 ; succès→201.
- **[DB]** `change_member_role` : cible owner→400 (`ensure_not_owner`) ; rétrograder le **dernier owner/admin**→409 (`ensure_admin_remains`) ; `owner` demandé→400. `remove_member` : retrait d'autrui exige admin+, auto-retrait OK ; owner→400 ; dernier admin→409.

## `handlers/workspaces.rs`
- **[DB]** `create` : org admin+ (member→403) ; créateur `admin` du ws ; slug unique `(org,slug)`.
- **[DB]** `list` : org admin/owner → tous les ws ; member → seulement les siens ; non-membre org→404. `get` : viewer+ (+`my_role`), non-membre→404.
- **[DB]** `update` : ws admin ; couleur `#rrggbb` (sinon 400, `""`→NULL). `delete` : ws admin ; **garde-fou** ≥1 projet→409.
- **[DB]** `add_member` : ws admin ; rôle∈{admin,editor,viewer} ; **cible doit appartenir à l'org** (JOIN) sinon 404 ; déjà membre→409.
- 🔴 **[DB] non-régression asymétrie** : `change_member_role`/`remove_member` — **aucune** protection « dernier admin » au niveau workspace (à confirmer intentionnel).

## `handlers/projects.rs`
- **[DB]** `create` : ws admin (editor→403) ; `name` vide→400 ; `tags=[]` défaut.
- **[U/DB]** `list` : viewer+ ; **liste blanche** `sort∈{updated_at,name,created_at}` / `order∈{asc,desc}` sinon 400 (**anti-injection ORDER BY**) ; `search` ILIKE ; `tag` containment JSONB ; pagination clampée ; `sort=name;DROP` → 400.
- **[DB]** `get` : viewer+ ; **IDOR** projet d'un autre ws → 404. `update` : editor+ (viewer→403), COALESCE, tags remplacés.
- **[DB]** `copy` : viewer sur source + editor sur cible ; même nom → `overwritten=true` ; agrège `missing_connections` ; isolation ; `audit.record("copy","project")`.
- **[DB]** `delete` : ws admin ; **garde-fou** ≥1 template actif → 409 (soft-deleted n'empêchent pas).

## `handlers/templates.rs`
- **[DB]** `create` : editor+ ; `current_version=0`. `list` : viewer+, exclut soft-deleted, `published` calculé (webhook enabled), ILIKE/tag/pagination.
- **[DB]** `callers` : templates du **ws** dont la dernière version contient un `pipeline/call` vers l'id (containment JSONB), exclut soi + soft-deleted ; **isolation** (autre ws jamais renvoyé). `list_workspace`/`overview` : viewer+, agrégats LEFT JOIN.
- **[DB]** `get` : viewer+ (ws **ou** ACL) + `latest_version` ; **IDOR/ACL** non-membre + ACL viewer → 200 ; ni l'un ni l'autre → 404.
- **[DB]** `update` : editor+, ignore soft-deleted (404).
- **[DB]** `delete` (soft) : editor+/ACL owner ; **publié** (webhook enabled) → 409 ; **référencé** en sous-pipeline du ws → 409 (noms, LIMIT 3) ; webhook désactivé/référence hors ws n'empêchent pas ; `audit`.
- **[DB]** `save_version` : editor+ ; version immuable `current_version+1` (transaction **FOR UPDATE**), **hash SHA-256** 64 hex ; numérotation séquentielle ; **[concurrence]** deux save simultanés sérialisés (UNIQUE `(template_id,version_number)`) ; template soft-deleted → 404 ; `audit`.
- **[DB]** `list_versions`/`get_version` : viewer+, sans/avec `content`, `author_name` LEFT JOIN. `rollback` : editor+, crée une **nouvelle** version depuis n (historique préservé).
- **[DB]** `export` : viewer+ `{format,export_version,name,description,tags,schema_version,content}` ; 🔴 **[SEC] aucun secret exporté** (connection_id = référence, jamais de credentials) ; sans version → `{nodes:[],edges:[]}`.
- **[DB]** `import` : editor+, crée template+v1 ; `name` vide→400 ; **round-trip export→import** conserve nodes/edges/tags ; `audit`.
- **[DB]** `copy`/`copy_template_into_project` : viewer source + editor projet cible ; même nom → écrase ; `missing_connections` ; `audit`.
- **[U/DB]** `collect_connection_ids` (dédup, ignore vides) ; `connection_warnings` (id absent du ws cible → signalé, non-UUID → signalé, aucune → `[]`).
- **[DB]** ACL (`list/add/change/remove_permission`) : `valid_permission∈{owner,editor,viewer}` ; add/change exigent **Admin** effectif ; cible **dans l'org du ws** sinon 404 ; upsert ; auto-retrait viewer OK ; `audit("share")`.
- 🔴 **[DB][SEC] non-régression escalade cross-workspace** : user externe partagé `owner` → `WsRole::Admin` sur ce template → peut add_permission/lire-écrire settings pipeline/supprimer/**exécuter** (donc lire données+credentials via l'exécution). Vérifier le confinement : `connections::list` du ws → **404** pour lui (pas d'accès direct aux autres ressources).

## `handlers/connections.rs`
- **[DB]** `create` : ws admin ; `name`/`connector_type` vides→400 ; `validate_capabilities∈{read,write,both}` ; credentials **chiffrés** avant stockage, réponse `has_credentials` sans secrets ; nom déjà pris→409 ; `audit`.
- **[DB]** `list`/`get` : editor+, secrets jamais exposés ; **IDOR** autre ws → 404. `update` : ws admin, COALESCE credentials (absents→conservés). `delete` : ws admin, autre ws→404.
- **[gRPC]** `test`/`introspect` : editor+, déchiffre, `ensure_fresh` OAuth, appelle le moteur ; échec cible = **200 `{ok:false}`** ; inexistante→404 ; moteur injoignable→500 (masqué). `test_draft` : non persisté, `connector_type` vide→400.

## `handlers/triggers.rs`
- **[U]** `validate_config` (**priorité, pur**) : cron (expression absente/invalide/valide 5-6 champs) ; once (`run_at` ISO) ; webhook (`path` len∈[3,64], charset, commence alphanumérique) ; file_watcher (path absolu/`..`→400) ; db_listen (`channel` valide) ; connector_watch (`source∈WATCH_SOURCES`, `connection_id` UUID, discord→`channel_id`) ; type inconnu→400.
- **[DB]** `create` : editor+ ; connector_watch → connexion du ws sinon 400 ; `next_run_at`/`watermark` dérivés ; webhook (path custom pris→409, sinon aléatoire 24 ; `secret`+`url` **uniquement à la création**, seul `secret_hash` stocké) ; **IDOR** autre ws→404.
- **[DB]** `list` viewer+ (**jamais** `secret_hash`) ; `list_schedules` (cron+once du ws) ; `update`/`delete`/`toggle` editor+ (toggle cron → recalcul `next_run_at`, pas de rattrapage).
- 🔴 **[DB][SEC] `receive_webhook` (public)** : path inconnu→404 ; **désactivé→404 indistinct** ; secret présent → header absent/mauvais→401, bon→202 ; payload objet → `webhook_payload` + champs primitifs en variables (non-primitifs ignorés) ; body absent→`Null` ; `last_fired_at` maj ; lance `start_execution` → 202. Confirmer qu'aucun webhook n'est jamais créé sans secret.

## `handlers/executions.rs`
- **[DB/gRPC]** `execute` : editor+ ; `mode∈{dev,prod}` sinon 400 ; `target_input` non-tableau→400 ; classification `trigger_type` (test/node/manual) ; `verbosity` clampé 2 ; sans version→400 ; nœud cible inexistant→400 ; 202 `{queued}`.
- **[DB]** `get`/`list`/`list_workspace` : viewer+ ; **IDOR** autre ws→404 ; filtres status/trigger_type ; `list_workspace` n'expose pas `bytes_processed`.
- 🔴 **[U/DB][SEC] `logs`** : viewer+ ; `read_log_slice` (fichier absent→`([],0)`, offset/limit, ligne non-JSON→`{raw}`) ; **DoS** : `limit` clampé **1000** (défaut 200), `limit=10_000_000` borné ; **IDOR** autre ws→404 ; chemin vient de la DB (pas du client).
- **[DB/gRPC]** `cancel` : **editor+** ; statut terminal→409 ; appelle moteur + maj status ; `audit`. `resume` : editor+ ; statut∉{error,cancelled}→409 ; sans version→400 ; résout connexions/plugins/sous-templates **scopés ws** ; 🔴 **non-régression** variables surchargées **non rejouées** (`HashMap::new()`).

## `handlers/stats.rs`
- **[U]** `period_days` : `7d/30d/90d` sinon 400.
- **[DB]** 6 endpoints viewer+ (non-membre→404), filtre période + `template_id` optionnel ; `duration` sur success uniquement ; `top_*` LIMIT 10 ; **isolation** via JOIN `p.workspace_id` ; `template_id` d'un autre ws → aucune fuite.

## `handlers/notifications.rs`
- **[U]** `validate` : `event_type∈{execution.success,execution.failure}` ; `channels` non vide ; email→`to` requis ; webhook→`url` http(s) ; canal inconnu (slack/discord/sms)→400.
- **[DB]** `create/update/delete` editor+, `list` viewer+ ; **IDOR** `{nid}` d'un autre template→404.
- **[DB]** `inbox` : 20 dernières de l'user + `unread` ; **IDOR** `mark_read` d'autrui → 0 ligne (filtre `user_id`) ; `mark_all_read` seulement ses non-lues.

## `handlers/plugins.rs`
- **[U]** `validate_manifest` : valide OK ; `name` invalide (vide/majuscules/espace/`-`début/unicode/>64)→400 ; `version` absente/>32→400 ; `type=connector`→**501** ; type inconnu→400 ; `interface≠transformer/v1`→400.
- **[DB]** `install` : ws admin ; base64 invalide→400 ; >50 Mo→400 ; magic `\0asm`→400 sinon ; écriture `DATA_DIR/plugins/{ws}/{name}/`, upsert `ON CONFLICT (workspace_id,name)` ; réponse sans `wasm_path`. `list` viewer+ ; `uninstall` admin, autre ws→404 (IDOR), supprime fichiers (échec toléré).

## `handlers/presets.rs`
- **[DB]** `list` viewer+ ; `create`/`delete` editor+ ; `name` vide→400 ; **cron invalide→400** ; nom pris→409 ; isolation par ws.

## `handlers/health.rs`
- **[U/DB/gRPC]** sans DB→`connected=false` ; avec DB→`SELECT 1` ; moteur up→bloc engine, down→`{healthy:false}` (jamais d'échec HTTP) ; pas d'auth.

## `handlers/audit.rs`
- **[DB]** `list` : **ws admin** (viewer/editor→403), pagination, tri desc, jointure email ; **isolation** `workspace_id=$1`.
- 🔴 **[DB][SEC] non-régression export CSV** : `format=csv` — colonnes `user_email/action/resource_type/resource_id` **non quotées et sans neutralisation** `= + - @` ; `details` quotée mais préfixe non neutralisé. Tests : valeur `=cmd|...`/`@SUM(...)` → doit être neutralisée (préfixe `'`) ; virgule/saut de ligne dans un champ non quoté → casse le CSV → échappement.

## `models.rs` / `settings.rs` / `executor.rs` / `scheduler.rs` / `notifier.rs` (modules support)
- **[U]** `UserPublic::from(User)` : ni `password_hash` ni `updated_at`. `Trigger`/`ConnectionInfo`/`TemplateVersionMeta` : pas de `secret_hash`/`credentials`.
- **[U]** `settings::merge` (ordre des niveaux, dernier non vide gagne, `source`) ; `validate_key` (10 KNOWN_KEYS).
- **[U]** `executor` : `variables_to_strings` ; `collect_pipeline_calls` (dédup) ; `event_to_json` (chaque variante → JSONL typé + `ts`, rows/schema invalides → `[]`).
- **[DB]** `executor::resolve_template_connections` : **connexion hors ws → 400** (bloque l'accès cross-workspace aux credentials) ; `resolve_sub_templates` scopé ws + **coupe les cycles** ; `resolve_template_plugins` (non installé→400) ; `resolved_limits` (défauts + surcharge hiérarchie).
- **[gRPC]** `launch`/`finalize` : Completed→success, Failed « annulée »→cancelled sinon error, Checkpoint→insert, flux interrompu→error ; écrit JSONL ; `finalize` ne modifie que `queued/running` (idempotence vs cancel) ; déclenche `notifier::dispatch`.
- **[U/DB]** `scheduler` : `next_cron_occurrence`/`normalize_cron` (5/6 champs), `glob_match`, `valid_channel` ; `fire_due_schedules` (once tiré une fois puis désactivé ; cron ré-armé ; expression invalide→désactivé) ; `poll_connector_watchers` (`poll_interval_s` clampé [15,3600], replanifié **avant** la sonde) ; `scan_file_watchers` (watermark) ; `db_listener`/LISTEN-NOTIFY.
- **[U/HTTP]** `notifier` : `sign` (HMAC stable, préfixe `sha256=`) ; `dispatch` (cancelled→rien ; best-effort) ; `in_app` (INSERT…SELECT par membre) ; `email` (SMTP non configuré→Err) ; 🔴 **[SEC] non-régression webhook SSRF** : URL validée seulement http(s), **aucune** restriction d'hôte → requête vers `169.254.169.254`/`localhost` part ; retries 3 + backoff `2^attempt`.

## Migrations `migrations/*.sql`
- **[DB]** CHECK rôles (org/ws/template_permissions/capabilities/mode/status/event_type/plugin_type) ; `triggers.trigger_type∈{cron,once,webhook,file_watcher,db_listen,connector_watch}` ; UNIQUE (`organizations.slug`, `workspaces(org,slug)`, `connections(ws,name)`, `template_versions(template,version)`, `plugins(ws,name)`, `schedule_presets(ws,name)`, index partiel `triggers.webhook_path`) ; ON DELETE CASCADE (ws/projet/template → enfants) ; SET NULL (owner/author/created_by/user_id audit) ; seed `settings_instance` = 10 clés alignées `KNOWN_KEYS`.

---

# Non-régression sécurité (consolidé)

| Faille | Emplacement | Test |
|---|---|---|
| Secret JWT par défaut | `config.rs::from_env` | refus/alerte en prod ; longueur mini |
| Énumération temporelle login | `handlers/auth.rs::login` | égalité statistique des temps |
| Refresh sans détection de réutilisation | `handlers/auth.rs::refresh` | rejeu consommé → révoquer la famille |
| Token WS en URL | `handlers/debug.rs::debug_ws` | ticket éphémère au lieu de `?access_token=` |
| `get_instance` sans admin | `handlers/settings.rs` | non-admin ne voit pas `smtp_password` |
| Absence de rate limiting | `auth.rs::login`/`register` | N tentatives → 429/lockout |
| State OAuth sans TTL | `handlers/oauth.rs::handle_callback` | state ancien refusé |
| Escalade cross-workspace ACL | `handlers/templates.rs` permissions | confinement au template |
| SSRF webhook notification | `notifier.rs::webhook` | blocage IP privées/metadata |
| Injection formule CSV audit | `handlers/audit.rs` export | neutralisation `= + - @` + quoting |
| DoS lecture logs | `executions.rs::read_log_slice` | borne `limit` 1000 |

# Points de testabilité à relayer
1. `oauth::post_token` : `token_url` en dur → rendre injectable (sinon exchange/refresh/ensure_fresh non testables en isolation).
2. Fonctions privées (`normalize_email`, `require_instance_admin` **dupliquée** oauth+settings, `apply_overrides`) → exposer `pub(crate)` ou tester via HTTP ; factoriser `require_instance_admin`.
3. Séparer CI **rapide** (tests [U] purs, sans DB) et **intégration** ([DB]/[gRPC]/[WS]/mocks).
