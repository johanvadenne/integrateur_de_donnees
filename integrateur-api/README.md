# integrateur-api

Backend API de l'intégrateur de données — Actix Web (Rust).

Voir la spécification complète : `spec-integrateur-v2.md` (repo de documentation).

## Rôle

- API REST (auth, organisations/workspaces/projets, templates, exécutions…)
- Authentification JWT + OAuth2, RBAC
- Orchestration : soumet les exécutions au moteur (`integrateur-engine`) via gRPC
- Persistance PostgreSQL (sqlx, migrations incluses)

## Développement

```bash
cp .env.example .env      # adapter DATABASE_URL
cargo run                 # applique les migrations et démarre sur :8080
curl http://localhost:8080/api/health
```

Sans PostgreSQL ni moteur démarrés, l'API démarre en mode dégradé et
`/api/health` reporte leur indisponibilité.

## Structure

```
src/
├── main.rs         # bootstrap
├── lib.rs          # AppState, déclaration des modules
├── config.rs       # configuration par variables d'environnement
├── errors.rs       # AppError → réponses HTTP JSON (codes stables pour l'i18n frontend)
├── middleware.rs   # CORS
├── grpc.rs         # client gRPC vers le moteur (code généré depuis proto/)
├── models.rs       # User, UserPublic, SessionInfo
├── repository.rs   # pagination (PageParams, Page<T>)
├── auth/           # argon2, JWT (15 min), refresh tokens (7 j, rotation), extracteur AuthUser
├── handlers/       # health, auth, users
└── routes.rs       # câblage des routes
proto/engine.proto  # copie synchronisée depuis integrateur-engine (source canonique)
migrations/         # migrations sqlx
tests/auth_flow.rs  # intégration (TEST_DATABASE_URL requis pour le flux complet)
```

## Authentification (T-020/T-022/T-023)

```
POST   /api/auth/register            { email, password, display_name? } → 201 + jetons
POST   /api/auth/login               { email, password } → jetons
POST   /api/auth/login/{provider}    OAuth2 google/github/microsoft → 501 (T-021 à venir)
POST   /api/auth/refresh             { refresh_token } → nouveaux jetons (rotation)
POST   /api/auth/logout              { refresh_token } → 204
GET    /api/users/me                 (Bearer) profil
PUT    /api/users/me                 (Bearer) { display_name?, avatar_url?, locale?, theme? }
PUT    /api/users/me/password        (Bearer) { current_password, new_password } → révoque les sessions
GET    /api/users/me/sessions        (Bearer) sessions actives
DELETE /api/users/me/sessions/{id}   (Bearer) → 204
```

Access token JWT HS256 de 15 min ; refresh token opaque de 7 jours stocké haché
(SHA-256) avec rotation à chaque utilisation. Tentatives journalisées dans `login_logs`.

## Entités métier (Sprint 3)

```
POST/GET           /api/organizations                     + /{id} (GET/PUT/DELETE)
GET/POST/PUT/DEL   /api/organizations/{id}/members[/{user_id}]
POST/GET           /api/organizations/{id}/workspaces
GET/PUT/DELETE     /api/workspaces/{id}                   + membres idem orgs
POST/GET           /api/workspaces/{id}/projects          (?search=&tag=&sort=&order=&page=)
GET/PUT/DELETE     /api/projects/{id}
POST/GET           /api/workspaces/{id}/connections       + /{id} (GET/PUT/DELETE), /{id}/test
POST/GET           /api/projects/{id}/templates           (?search=&tag=&page=)
GET/PUT/DELETE     /api/templates/{id}                    (DELETE = soft delete)
POST/GET           /api/templates/{id}/versions           + /{n} (GET), /rollback/{n} (POST)
GET/PUT            /api/settings/instance                 (PUT : admin d'instance)
GET/PUT            /api/{workspaces|projects|templates}/{id}/settings
```

- **RBAC** : org owner > admin > member ; workspace admin > editor > viewer ;
  un org admin est implicitement ws admin. Non-membre → 404 (pas de fuite d'existence).
- **Connexions** : credentials chiffrés AES-256-GCM (`ENCRYPTION_KEY`), jamais restitués
  par l'API (`has_credentials` seulement).
- **Versionnement** : chaque sauvegarde crée une version immuable numérotée avec hash
  SHA-256 ; le rollback crée une nouvelle version (historique intact).
- **Settings** : résolution pipeline → projet → workspace → instance, chaque valeur
  effective annotée de son origine ; `null` supprime une surcharge.

## gRPC

`proto/engine.proto` est une **copie** ; la source canonique vit dans
`integrateur-engine/proto/engine.proto`. La CI vérifie la synchronisation.
`protoc` est fourni par `protoc-bin-vendored` : rien à installer.

## Licence

AGPLv3 ou BSL — à finaliser (voir spec §1).
