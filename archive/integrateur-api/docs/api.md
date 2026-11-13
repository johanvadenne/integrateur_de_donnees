# Documentation API (T-115)

Base : `/api`. Authentification : `Authorization: Bearer <access_token>`
(JWT 15 min ; rafraîchir via le refresh token, rotation à chaque usage).
Erreurs : `{ "error": "<code_stable>", "message": "<texte>" }`.

Rôles workspace : `viewer < editor < admin` (un admin d'organisation est
admin de tous ses workspaces). Codes : 401 non authentifié, 403 refusé,
404 introuvable **ou hors droits**, 409 conflit, 501 non implémenté.

## Authentification

| Méthode | Route | Description |
|---------|-------|-------------|
| POST | `/auth/register` | `{email, password, display_name?}` → 201 + jetons |
| POST | `/auth/login` | `{email, password}` → jetons |
| POST | `/auth/login/{google\|github\|microsoft}` | OAuth2 — 501 (T-021) |
| POST | `/auth/refresh` | `{refresh_token}` → nouveaux jetons (rotation) |
| POST | `/auth/logout` | `{refresh_token}` → 204 |
| GET/PUT | `/users/me` | Profil (`display_name`, `avatar_url`, `locale`, `theme`) |
| PUT | `/users/me/password` | `{current_password, new_password}` — révoque les sessions |
| GET | `/users/me/sessions` · DELETE `/users/me/sessions/{id}` | Sessions actives |

## Organisations, workspaces, projets

| Méthode | Route |
|---------|-------|
| POST/GET | `/organizations` — GET/PUT/DELETE `/organizations/{id}` |
| GET/POST | `/organizations/{id}/members` — PUT/DELETE `/organizations/{id}/members/{user_id}` |
| POST/GET | `/organizations/{id}/workspaces` — GET/PUT/DELETE `/workspaces/{id}` |
| GET/POST | `/workspaces/{id}/members` — PUT/DELETE `/workspaces/{id}/members/{user_id}` |
| POST/GET | `/workspaces/{id}/projects` — GET/PUT/DELETE `/projects/{id}` |

## Connexions (secrets chiffrés AES-256-GCM)

| Méthode | Route | Notes |
|---------|-------|-------|
| POST/GET | `/workspaces/{id}/connections` | admin crée ; les secrets ne sont jamais restitués |
| GET/PUT/DELETE | `/workspaces/{id}/connections/{conn_id}` | |
| POST | `/workspaces/{id}/connections/{conn_id}/test` | Teste la connexion |

## Templates et versions

| Méthode | Route | Notes |
|---------|-------|-------|
| POST/GET | `/projects/{id}/templates` | |
| GET/PUT/DELETE | `/templates/{id}` | DELETE = soft delete |
| POST/GET | `/templates/{id}/versions` | Versions immuables, hash SHA-256, `commit_message?` |
| GET | `/templates/{id}/versions/{n}` | Contenu d'une version |
| POST | `/templates/{id}/rollback/{n}` | Crée une nouvelle version depuis la n |
| GET/PUT | `/templates/{id}/settings` | Aussi sur workspace/projet/`/settings/instance` — résolution hiérarchique |

## Exécutions

| Méthode | Route | Notes |
|---------|-------|-------|
| POST | `/templates/{id}/execute` | `{variables?, mode?: dev\|prod, version?}` → 202 `{execution_id}` |
| GET | `/templates/{id}/executions` | Historique paginé |
| GET | `/workspaces/{id}/executions` | Historique workspace — filtres `status`, `trigger_type` |
| GET | `/executions/{id}` | Statut + métriques |
| GET | `/executions/{id}/logs?offset&limit` | Logs JSONL paginés |
| POST | `/executions/{id}/cancel` | Annulation |
| POST | `/executions/{id}/resume` | Reprise depuis le dernier checkpoint (statut error/cancelled) |

## Triggers

| Méthode | Route | Notes |
|---------|-------|-------|
| POST/GET | `/templates/{id}/triggers` | Types : `cron` (`{expression}`), `webhook`, `file_watcher` (`{path, pattern}`), `db_listen` (`{channel}`) |
| PUT/DELETE | `/templates/{id}/triggers/{tid}` | |
| PUT | `/templates/{id}/triggers/{tid}/toggle` | |
| POST | `/hooks/{path}` | **Public** — header `X-Webhook-Secret` ; body → `{{var.webhook_payload}}` |

À la création d'un webhook, la réponse contient `secret` et `url` **une seule fois**.

## Notifications

| Méthode | Route | Notes |
|---------|-------|-------|
| POST/GET | `/templates/{id}/notifications` | `{event_type: execution.success\|failure, channels: [in_app\|email\|webhook], config}` |
| PUT/DELETE | `/templates/{id}/notifications/{nid}` | |
| GET | `/notifications` | Inbox : 20 dernières + `unread` |
| PUT | `/notifications/{id}/read` · `/notifications/read-all` | |

Webhook sortant : POST JSON signé `X-Integrateur-Signature: sha256=<hex HMAC-SHA256(secret, body)>`, 3 tentatives.

## Plugins WASM

| Méthode | Route | Notes |
|---------|-------|-------|
| POST | `/workspaces/{id}/plugins` | admin — `{manifest, wasm_base64, icon_svg?}` (voir docs/plugins.md du moteur) |
| GET | `/workspaces/{id}/plugins` — DELETE `…/{plugin_id}` | |

## Statistiques et audit

| Méthode | Route | Notes |
|---------|-------|-------|
| GET | `/workspaces/{id}/stats/executions` | `?period=7d\|30d\|90d&template_id?` — par jour et statut |
| GET | `…/stats/success-rate` · `…/stats/duration` · `…/stats/volume` | |
| GET | `…/stats/top-pipelines` · `…/stats/top-errors` | |
| GET | `/workspaces/{id}/audit` | admin — `?format=csv` pour l'export |

## Exemple complet (curl)

```bash
TOKEN=$(curl -s -X POST localhost:8081/api/auth/login \
  -H 'Content-Type: application/json' \
  -d '{"email":"moi@exemple.fr","password":"…"}' | jq -r .access_token)

curl -s -X POST localhost:8081/api/templates/$TPL/execute \
  -H "Authorization: Bearer $TOKEN" -H 'Content-Type: application/json' \
  -d '{"variables":{"table":"clients"}}'
```
