//! API BorderFlow — auth, environnements, hiérarchie, paramètres (FT-01 / FT-02).

mod access;
mod auth;
mod boot_secrets;
mod connections;
mod connectors;
mod crypto;
mod egress;
mod error;
mod executions;
mod expr;
mod flows;
#[cfg(test)]
mod ft09_checks;
mod hierarchy;
mod orgs;
mod engine_client;
mod engine_tls;
mod rate_limit;
mod runner;
mod script_runtime;
mod settings;
mod state;
mod tabular;
mod webhooks;
mod schedules;
mod oauth;
mod presets;
mod schema_registry;
mod slack_events;
mod alerts;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use actix_cors::Cors;
use actix_web::middleware::DefaultHeaders;
use actix_web::{web, App, HttpServer};
use sqlx::postgres::PgPoolOptions;
use state::AppState;
use uuid::Uuid;

fn build_cors() -> Cors {
    let raw = std::env::var("CORS_ALLOWED_ORIGIN").unwrap_or_else(|_| {
        "http://localhost:5173,http://127.0.0.1:5173".into()
    });
    let allowed: HashSet<String> = raw
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    Cors::default()
        .allowed_origin_fn(move |origin, _req_head| {
            origin
                .to_str()
                .map(|o| allowed.contains(o))
                .unwrap_or(false)
        })
        .allowed_methods(vec!["GET", "POST", "PUT", "DELETE", "OPTIONS"])
        .allowed_headers(vec![
            actix_web::http::header::AUTHORIZATION,
            actix_web::http::header::CONTENT_TYPE,
            actix_web::http::header::HeaderName::from_static("x-borderflow-secret"),
        ])
        .supports_credentials()
        .max_age(3600)
}

fn security_headers() -> DefaultHeaders {
    let mut headers = DefaultHeaders::new()
        .add(("X-Content-Type-Options", "nosniff"))
        .add(("X-Frame-Options", "DENY"))
        .add(("Referrer-Policy", "no-referrer"));
    if matches!(
        std::env::var("ENABLE_HSTS")
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str(),
        "1" | "true" | "yes" | "on"
    ) {
        headers = headers.add((
            "Strict-Transport-Security",
            "max-age=31536000; includeSubDomains",
        ));
    }
    headers
}

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    let database_url = std::env::var("DATABASE_URL").unwrap_or_else(|_| {
        "postgres://borderflow:borderflow@127.0.0.1:5432/borderflow".into()
    });
    let jwt_secret = boot_secrets::resolve_jwt_secret();
    let encryption_key = crypto::resolve_encryption_key();
    // Résolu tôt pour fail-fast avant listen (client engine lazy ensuite).
    let _engine_token = boot_secrets::resolve_engine_auth_token();
    let bind = std::env::var("BIND_ADDR").unwrap_or_else(|_| "127.0.0.1:8080".into());

    let pool = PgPoolOptions::new()
        .max_connections(10)
        .connect(&database_url)
        .await
        .unwrap_or_else(|e| {
            eprintln!("Impossible de se connecter à Postgres ({database_url}): {e}");
            eprintln!("Démarrez la base : docker compose -f deploy/docker-compose.yml up -d db");
            std::process::exit(1);
        });

    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .unwrap_or_else(|e| {
            eprintln!("Migrations échouées : {e}");
            std::process::exit(1);
        });

    seed_demo_if_empty(&pool)
        .await
        .unwrap_or_else(|e| {
            eprintln!("Seed démo échoué : {e}");
            std::process::exit(1);
        });

    ensure_campaign_viewer(&pool)
        .await
        .unwrap_or_else(|e| {
            eprintln!("Seed viewer campagne échoué : {e}");
            std::process::exit(1);
        });

    let state = AppState {
        pool,
        jwt_secret,
        encryption_key,
        cancel_flags: Arc::new(Mutex::new(HashMap::new())),
        active_evals: Arc::new(Mutex::new(HashMap::new())),
    };

    println!("BorderFlow API listening on http://{bind}");
    println!("Demo user: demo@borderflow.local / BorderFlow1!");

    schedules::spawn_ticker(state.clone());

    HttpServer::new(move || {
        App::new()
            .app_data(web::Data::new(state.clone()))
            .wrap(security_headers())
            .wrap(build_cors())
            .route("/health", web::get().to(health))
            .service(
                web::scope("/api/auth")
                    .wrap(rate_limit::AuthRateLimit)
                    .route("/login", web::post().to(auth::login))
                    .route("/register", web::post().to(auth::register))
                    .route("/logout", web::post().to(auth::logout))
                    .route("/refresh", web::post().to(auth::refresh)),
            )
            .service(
                web::scope("/api/users")
                    .route("/me", web::get().to(auth::me))
                    .route("/me/password", web::put().to(auth::change_password)),
            )
            .service(
                web::scope("/api/environments")
                    .route("", web::get().to(orgs::list_environments))
                    .route("", web::post().to(orgs::create_environment))
                    .route("/{id}/tree", web::get().to(hierarchy::tree))
                    .route("/{id}/branches", web::post().to(hierarchy::create_branch))
                    .route("/{id}/members", web::get().to(settings::list_members))
                    .route("/{id}/members", web::post().to(settings::add_member))
                    .route(
                        "/{id}/members/{user_id}",
                        web::put().to(settings::update_member),
                    )
                    .route(
                        "/{id}/members/{user_id}",
                        web::delete().to(settings::remove_member),
                    )
                    .route(
                        "/{id}/permissions",
                        web::get().to(settings::list_permissions),
                    )
                    .route(
                        "/{id}/permissions",
                        web::put().to(settings::set_permission),
                    )
                    .route("/{id}/resources", web::get().to(settings::list_resources))
                    .route(
                        "/{id}/connections",
                        web::get().to(connections::list),
                    )
                    .route(
                        "/{id}/connections",
                        web::post().to(connections::create),
                    )
                    .route(
                        "/{id}/connections/{conn_id}",
                        web::get().to(connections::get),
                    )
                    .route(
                        "/{id}/connections/{conn_id}",
                        web::put().to(connections::update),
                    )
                    .route(
                        "/{id}/connections/{conn_id}",
                        web::delete().to(connections::delete),
                    )
                    .route(
                        "/{id}/connections/{conn_id}/test",
                        web::post().to(connections::test),
                    )
                    .route(
                        "/{id}/connections/{conn_id}/read",
                        web::post().to(connections::read),
                    )
                    .route(
                        "/{id}/connections/{conn_id}/sheets",
                        web::post().to(connections::list_sheets),
                    )
                    .route(
                        "/{id}/connections/{conn_id}/browse",
                        web::get().to(connections::browse),
                    )
                    .route(
                        "/{id}/fs/browse",
                        web::get().to(connections::browse_host),
                    )
                    .route(
                        "/{id}/fs/pick-dir",
                        web::post().to(connections::pick_host_dir),
                    )
                    .route("/{id}/webhooks", web::post().to(webhooks::create_or_rotate))
                    .route(
                        "/{id}/webhook-events",
                        web::get().to(webhooks::list_ingest_events),
                    )
                    .route(
                        "/{id}/flows/{flow_id}/webhook",
                        web::get().to(webhooks::get_for_flow),
                    )
                    .route(
                        "/{id}/flows/{flow_id}/webhook",
                        web::delete().to(webhooks::revoke),
                    )
                    .route("/{id}/schedules", web::get().to(schedules::list_for_environment))
                    .route("/{id}/schedules", web::post().to(schedules::upsert))
                    .route(
                        "/{id}/schedules/{schedule_id}",
                        web::patch().to(schedules::patch_schedule),
                    )
                    .route(
                        "/{id}/schedules/{schedule_id}",
                        web::delete().to(schedules::delete_schedule),
                    )
                    .route(
                        "/{id}/flows/{flow_id}/schedule",
                        web::get().to(schedules::get_for_flow),
                    )
                    .route(
                        "/{id}/flows/{flow_id}/schedule",
                        web::delete().to(schedules::revoke),
                    )
                    .route("/{id}/oauth/start", web::get().to(oauth::start))
                    .route(
                        "/{id}/connections/{conn_id}/unity",
                        web::get().to(connections::browse_unity),
                    )
                    .route(
                        "/{id}/schema-registry/subjects",
                        web::get().to(schema_registry::list_subjects_api),
                    )
                    .route(
                        "/{id}/schema-registry/subjects/{subject}/versions",
                        web::get().to(schema_registry::list_versions_api),
                    )
                    .route(
                        "/{id}/slack-apps",
                        web::post().to(slack_events::upsert_app),
                    )
                    .route(
                        "/{id}/alerts",
                        web::get().to(alerts::get_settings),
                    )
                    .route(
                        "/{id}/alerts",
                        web::put().to(alerts::upsert_settings),
                    )
                    .route(
                        "/{id}/alerts/test",
                        web::post().to(alerts::test_alert),
                    )
                    .route(
                        "/{id}/alerts/purge",
                        web::post().to(alerts::purge_retention),
                    ),
            )
            .route("/api/hooks/{id}", web::post().to(webhooks::ingest))
            .route(
                "/api/slack/events/{id}",
                web::post().to(slack_events::ingest),
            )
            .route("/api/oauth/callback", web::get().to(oauth::callback))
            .route("/api/http-presets", web::get().to(presets::list_http_presets))
            .route(
                "/api/branches/{id}/projects",
                web::post().to(hierarchy::create_project),
            )
            .route(
                "/api/branches/{id}",
                web::put().to(hierarchy::rename_branch),
            )
            .route(
                "/api/branches/{id}",
                web::delete().to(hierarchy::delete_branch),
            )
            .route(
                "/api/projects/{id}/folders",
                web::post().to(hierarchy::create_folder),
            )
            .route(
                "/api/projects/{id}",
                web::put().to(hierarchy::rename_project),
            )
            .route(
                "/api/projects/{id}",
                web::delete().to(hierarchy::delete_project),
            )
            .route(
                "/api/folders/{id}/flows",
                web::get().to(flows::list_flows),
            )
            .route(
                "/api/folders/{id}/flows",
                web::post().to(flows::create_flow),
            )
            .route(
                "/api/folders/{id}",
                web::put().to(hierarchy::rename_folder),
            )
            .route(
                "/api/folders/{id}",
                web::delete().to(hierarchy::delete_folder),
            )
            .route("/api/flows/{id}", web::get().to(flows::get_flow))
            .route("/api/flows/{id}", web::put().to(flows::update_flow))
            .route("/api/flows/{id}", web::delete().to(flows::delete_flow))
            .route("/api/flows/{id}/run", web::post().to(flows::run_flow))
            .route(
                "/api/flows/{id}/publish",
                web::post().to(flows::publish_flow),
            )
            .route(
                "/api/flows/{id}/unpublish",
                web::post().to(flows::unpublish_flow),
            )
            .route(
                "/api/flows/{id}/versions",
                web::get().to(flows::list_flow_versions),
            )
            .route(
                "/api/flows/{id}/nodes/{node_id}/test",
                web::post().to(flows::test_flow_node),
            )
            .route("/api/executions", web::get().to(executions::list_executions))
            .route(
                "/api/executions/{id}",
                web::get().to(executions::get_execution),
            )
            .route(
                "/api/executions/{id}/logs",
                web::get().to(executions::get_execution_logs),
            )
            .route(
                "/api/executions/{id}/cancel",
                web::post().to(executions::cancel_execution),
            )
    })
    .bind(bind)?
    .run()
    .await
}

async fn health() -> actix_web::HttpResponse {
    actix_web::HttpResponse::Ok().json(serde_json::json!({ "status": "ok" }))
}

async fn seed_demo_if_empty(pool: &sqlx::PgPool) -> Result<(), sqlx::Error> {
    let user_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
        .fetch_one(pool)
        .await?;
    if user_count > 0 {
        return Ok(());
    }

    let demo_id = Uuid::new_v4();
    let env_id = Uuid::new_v4();
    let branch_id = Uuid::new_v4();
    let project_id = Uuid::new_v4();
    let folder_id = Uuid::new_v4();
    let password_hash =
        auth::hash_password("BorderFlow1!").expect("hash demo password");

    let mut tx = pool.begin().await?;

    sqlx::query(
        "INSERT INTO users (id, email, password_hash, display_name) VALUES ($1, $2, $3, $4)",
    )
    .bind(demo_id)
    .bind("demo@borderflow.local")
    .bind(&password_hash)
    .bind("Demo")
    .execute(&mut *tx)
    .await?;

    sqlx::query("INSERT INTO environments (id, name) VALUES ($1, $2)")
        .bind(env_id)
        .bind("Environnement démo")
        .execute(&mut *tx)
        .await?;

    sqlx::query(
        "INSERT INTO environment_members (environment_id, user_id, role) VALUES ($1, $2, 'admin')",
    )
    .bind(env_id)
    .bind(demo_id)
    .execute(&mut *tx)
    .await?;

    sqlx::query("INSERT INTO branches (id, environment_id, name) VALUES ($1, $2, $3)")
        .bind(branch_id)
        .bind(env_id)
        .bind("main")
        .execute(&mut *tx)
        .await?;

    sqlx::query(
        r#"
        INSERT INTO projects (id, branch_id, name, description, created_by)
        VALUES ($1, $2, $3, $4, $5)
        "#,
    )
    .bind(project_id)
    .bind(branch_id)
    .bind("Intégrations")
    .bind("Projet démo pour les flux d’intégration.")
    .bind(demo_id)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO folders (id, project_id, name, description, created_by)
        VALUES ($1, $2, $3, $4, $5)
        "#,
    )
    .bind(folder_id)
    .bind(project_id)
    .bind("Sources")
    .bind("Dossier des connecteurs sources.")
    .bind(demo_id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(())
}

/// Compte Viewer campagne (FT-15) — idempotent. Droits dossier = grants via API / UI.
async fn ensure_campaign_viewer(pool: &sqlx::PgPool) -> Result<(), sqlx::Error> {
    let email = "viewer@borderflow.local";
    let existing: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
            .bind(email)
            .fetch_optional(pool)
            .await?;
    if existing.is_some() {
        return Ok(());
    }

    let viewer_id = Uuid::new_v4();
    let password_hash =
        auth::hash_password("BorderFlow1!").expect("hash viewer password");
    sqlx::query(
        "INSERT INTO users (id, email, password_hash, display_name) VALUES ($1, $2, $3, $4)",
    )
    .bind(viewer_id)
    .bind(email)
    .bind(&password_hash)
    .bind("Viewer Campagne")
    .execute(pool)
    .await?;

    println!("Campagne viewer: {email} / BorderFlow1!");
    Ok(())
}
