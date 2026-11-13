//! Test d'intégration des entités métier (Sprint 3) :
//! org → workspace → projet → template + versions + rollback,
//! connexions chiffrées, settings hiérarchiques, isolation RBAC.
//!
//! Nécessite TEST_DATABASE_URL (sinon sauté).

use actix_web::{test, web, App};
use integrateur_api::{config::AppConfig, routes, AppState};
use serde_json::{json, Value};

const TEST_KEY: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";

fn test_config() -> AppConfig {
    // Tests entities_flow. Instruction user: « ok tu peux maintenant continuer ».
    AppConfig {
        host: "127.0.0.1".into(),
        port: 0,
        database_url: None,
        db_max_connections: 2,
        jwt_secret: "secret-de-test".into(),
        encryption_key: Some(TEST_KEY.into()),
        engine_grpc_url: "http://127.0.0.1:59999".into(),
        engine_grpc_token: None,
        data_dir: "./data".into(),
        cors_allowed_origin: None,
        api_public_url: "http://localhost:8081".into(),
        frontend_url: "http://localhost:5173".into(),
    }
}

macro_rules! call {
    ($app:expr, $method:ident, $uri:expr, $token:expr) => {{
        let req = test::TestRequest::$method()
            .uri($uri)
            .insert_header(("Authorization", format!("Bearer {}", $token)))
            .to_request();
        test::call_service(&$app, req).await
    }};
    ($app:expr, $method:ident, $uri:expr, $token:expr, $body:expr) => {{
        let req = test::TestRequest::$method()
            .uri($uri)
            .insert_header(("Authorization", format!("Bearer {}", $token)))
            .set_json($body)
            .to_request();
        test::call_service(&$app, req).await
    }};
}

#[actix_web::test]
async fn entities_flow() {
    let Ok(url) = std::env::var("TEST_DATABASE_URL") else {
        eprintln!("TEST_DATABASE_URL absente : test d'intégration sauté");
        return;
    };
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(2)
        .connect(&url)
        .await
        .expect("connexion à la base de test");
    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .expect("migrations");

    let app = test::init_service(
        App::new()
            .app_data(web::Data::new(AppState {
                db: Some(pool.clone()),
                config: test_config(),
                rate_limiter: std::sync::Arc::new(
                    integrateur_api::rate_limit::RateLimiter::new(1000, 60),
                ),
            }))
            .configure(routes::configure),
    )
    .await;

    // Deux utilisateurs : A (créateur) et B (étranger)
    let suffix = uuid::Uuid::new_v4().simple().to_string();
    let mut tokens = Vec::new();
    for who in ["a", "b"] {
        let req = test::TestRequest::post()
            .uri("/api/auth/register")
            .set_json(json!({
                "email": format!("{who}-{suffix}@integrateur.test"),
                "password": "motdepasse42fort"
            }))
            .to_request();
        let res = test::call_service(&app, req).await;
        assert_eq!(res.status(), 201);
        let body: Value = test::read_body_json(res).await;
        tokens.push(body["access_token"].as_str().unwrap().to_string());
    }
    let (a, b) = (&tokens[0], &tokens[1]);

    // A crée org → workspace → projet
    let res = call!(
        app,
        post,
        "/api/organizations",
        a,
        json!({ "name": "Acme Data" })
    );
    assert_eq!(res.status(), 201, "création org");
    let org: Value = test::read_body_json(res).await;
    let org_id = org["id"].as_str().unwrap();

    let res = call!(
        app,
        post,
        &format!("/api/organizations/{org_id}/workspaces"),
        a,
        json!({ "name": "Prod" })
    );
    assert_eq!(res.status(), 201, "création workspace");
    let ws: Value = test::read_body_json(res).await;
    let ws_id = ws["id"].as_str().unwrap();

    let res = call!(
        app,
        post,
        &format!("/api/workspaces/{ws_id}/projects"),
        a,
        json!({ "name": "Imports", "tags": ["etl"] })
    );
    assert_eq!(res.status(), 201, "création projet");
    let project: Value = test::read_body_json(res).await;
    let project_id = project["id"].as_str().unwrap();

    // B (non membre) ne voit rien : 404, pas 403 (pas de fuite d'existence)
    let res = call!(app, get, &format!("/api/organizations/{org_id}"), b);
    assert_eq!(res.status(), 404, "isolation org");
    let res = call!(app, get, &format!("/api/workspaces/{ws_id}"), b);
    assert_eq!(res.status(), 404, "isolation workspace");

    // Template + 2 versions + rollback
    let res = call!(
        app,
        post,
        &format!("/api/projects/{project_id}/templates"),
        a,
        json!({ "name": "Import CSV" })
    );
    assert_eq!(res.status(), 201, "création template");
    let tpl: Value = test::read_body_json(res).await;
    let tpl_id = tpl["id"].as_str().unwrap();
    assert_eq!(tpl["current_version"], 0);

    let res = call!(
        app,
        post,
        &format!("/api/templates/{tpl_id}/versions"),
        a,
        json!({ "content": { "nodes": [1] }, "commit_message": "v1" })
    );
    assert_eq!(res.status(), 201, "version 1");
    let res = call!(
        app,
        post,
        &format!("/api/templates/{tpl_id}/versions"),
        a,
        json!({ "content": { "nodes": [1, 2] }, "commit_message": "v2" })
    );
    assert_eq!(res.status(), 201, "version 2");
    let v2: Value = test::read_body_json(res).await;
    assert_eq!(v2["version_number"], 2);
    assert_eq!(v2["hash_sha256"].as_str().unwrap().len(), 64);

    let res = call!(app, post, &format!("/api/templates/{tpl_id}/rollback/1"), a);
    assert_eq!(res.status(), 201, "rollback");
    let v3: Value = test::read_body_json(res).await;
    assert_eq!(
        v3["version_number"], 3,
        "le rollback crée une nouvelle version"
    );
    assert_eq!(
        v3["content"],
        json!({ "nodes": [1] }),
        "contenu restauré de v1"
    );

    // Connexion avec secrets : jamais restitués
    let res = call!(
        app,
        post,
        &format!("/api/workspaces/{ws_id}/connections"),
        a,
        json!({
            "name": "BDD Prod",
            "connector_type": "postgresql",
            "config": { "host": "db.example.com" },
            "credentials": { "password": "s3cret" }
        })
    );
    assert_eq!(res.status(), 201, "création connexion");
    let conn: Value = test::read_body_json(res).await;
    assert_eq!(conn["has_credentials"], true);
    assert!(
        conn.get("credentials").is_none(),
        "les secrets ne sortent jamais"
    );
    assert!(conn.get("credentials_encrypted").is_none());

    // Settings : surcharge workspace + héritage
    let res = call!(
        app,
        put,
        &format!("/api/workspaces/{ws_id}/settings"),
        a,
        json!({ "max_memory_mb": 1024 })
    );
    assert_eq!(res.status(), 200, "surcharge settings");
    let settings: Value = test::read_body_json(res).await;
    assert_eq!(settings["max_memory_mb"]["value"], 1024);
    assert_eq!(settings["max_memory_mb"]["source"], "workspace");
    assert_eq!(
        settings["default_on_error"]["source"], "instance",
        "héritage"
    );

    // Réinitialisation par null
    let res = call!(
        app,
        put,
        &format!("/api/workspaces/{ws_id}/settings"),
        a,
        json!({ "max_memory_mb": null })
    );
    assert_eq!(res.status(), 200);
    let settings: Value = test::read_body_json(res).await;
    assert_eq!(
        settings["max_memory_mb"]["source"], "instance",
        "surcharge supprimée"
    );

    // Settings instance : refusé sans is_admin
    let res = call!(
        app,
        put,
        "/api/settings/instance",
        a,
        json!({ "max_memory_mb": 2048 })
    );
    assert_eq!(res.status(), 403, "instance réservée aux admins");
}
