//! Test d'intégration du flux d'authentification (T-020/T-022/T-023).
//!
//! Nécessite une base PostgreSQL de test :
//! `TEST_DATABASE_URL=postgresql://user:pass@localhost:5432/integrateur_test cargo test`
//! Sans cette variable, le test est sauté (les tests unitaires restent exécutés).

use actix_web::{test, web, App};
use integrateur_api::{config::AppConfig, routes, AppState};
use serde_json::{json, Value};

fn test_config() -> AppConfig {
    AppConfig {
        host: "127.0.0.1".into(),
        port: 0,
        database_url: None,
        db_max_connections: 2,
        jwt_secret: "secret-de-test".into(),
        encryption_key: None,
        engine_grpc_url: "http://127.0.0.1:59999".into(),
        data_dir: "./data".into(),
        cors_allowed_origin: None,
        api_public_url: "http://localhost:8081".into(),
        frontend_url: "http://localhost:5173".into(),
    }
}

macro_rules! test_app {
    ($state:expr) => {
        test::init_service(
            App::new()
                .app_data(web::Data::new($state))
                .configure(routes::configure),
        )
        .await
    };
}

/// Sans base de données, les endpoints auth répondent 503 (mode dégradé).
#[actix_web::test]
async fn degraded_mode_returns_503() {
    let app = test_app!(AppState {
        db: None,
        config: test_config()
    });
    let req = test::TestRequest::post()
        .uri("/api/auth/login")
        .set_json(json!({ "email": "a@b.fr", "password": "x" }))
        .to_request();
    let res = test::call_service(&app, req).await;
    assert_eq!(res.status(), 503);
}

/// Les providers OAuth2 répondent 501 (T-021 non implémenté), sans BDD requise.
#[actix_web::test]
async fn oauth_stub_returns_501() {
    let app = test_app!(AppState {
        db: None,
        config: test_config()
    });
    let req = test::TestRequest::post()
        .uri("/api/auth/login/google")
        .set_json(json!({}))
        .to_request();
    let res = test::call_service(&app, req).await;
    assert_eq!(res.status(), 501);
}

/// Flux complet : register → me → refresh (rotation) → revoke.
#[actix_web::test]
async fn full_auth_flow() {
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

    let email = format!("test-{}@integrateur.test", uuid::Uuid::new_v4().simple());
    let app = test_app!(AppState {
        db: Some(pool.clone()),
        config: test_config()
    });

    // Inscription
    let req = test::TestRequest::post()
        .uri("/api/auth/register")
        .set_json(json!({ "email": email, "password": "motdepasse42fort" }))
        .to_request();
    let res = test::call_service(&app, req).await;
    assert_eq!(res.status(), 201, "register");
    let body: Value = test::read_body_json(res).await;
    let access = body["access_token"].as_str().unwrap().to_string();
    let refresh = body["refresh_token"].as_str().unwrap().to_string();
    assert_eq!(body["user"]["email"], email.as_str());
    assert!(
        body["user"]["password_hash"].is_null(),
        "le hash ne doit pas fuiter"
    );

    // Route protégée avec JWT
    let req = test::TestRequest::get()
        .uri("/api/users/me")
        .insert_header(("Authorization", format!("Bearer {access}")))
        .to_request();
    let res = test::call_service(&app, req).await;
    assert_eq!(res.status(), 200, "me avec JWT");

    // Route protégée sans JWT → 401
    let req = test::TestRequest::get().uri("/api/users/me").to_request();
    let res = test::call_service(&app, req).await;
    assert_eq!(res.status(), 401, "me sans JWT");

    // Refresh avec rotation
    let req = test::TestRequest::post()
        .uri("/api/auth/refresh")
        .set_json(json!({ "refresh_token": refresh }))
        .to_request();
    let res = test::call_service(&app, req).await;
    assert_eq!(res.status(), 200, "refresh");
    let body: Value = test::read_body_json(res).await;
    let new_refresh = body["refresh_token"].as_str().unwrap().to_string();
    assert_ne!(new_refresh, refresh, "le refresh token doit tourner");

    // L'ancien refresh token est invalidé
    let req = test::TestRequest::post()
        .uri("/api/auth/refresh")
        .set_json(json!({ "refresh_token": refresh }))
        .to_request();
    let res = test::call_service(&app, req).await;
    assert_eq!(res.status(), 401, "ancien refresh token rejeté");

    // Logout révoque la session courante
    let req = test::TestRequest::post()
        .uri("/api/auth/logout")
        .set_json(json!({ "refresh_token": new_refresh }))
        .to_request();
    let res = test::call_service(&app, req).await;
    assert_eq!(res.status(), 204, "logout");
}
