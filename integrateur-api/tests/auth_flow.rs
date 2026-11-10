//! Test d'intégration du flux d'authentification (T-020/T-022/T-023).
//!
//! Nécessite une base PostgreSQL de test :
//! `TEST_DATABASE_URL=postgresql://user:pass@localhost:5432/integrateur_test cargo test`
//! Sans cette variable, le test est sauté (les tests unitaires restent exécutés).

use actix_web::{test, web, App};
use integrateur_api::{config::AppConfig, routes, AppState};
use serde_json::{json, Value};

fn test_config() -> AppConfig {
    // Tests intégration auth. Instruction user: « ok tu peux maintenant continuer ».
    AppConfig {
        host: "127.0.0.1".into(),
        port: 0,
        database_url: None,
        db_max_connections: 2,
        jwt_secret: "secret-de-test".into(),
        encryption_key: None,
        engine_grpc_url: "http://127.0.0.1:59999".into(),
        engine_grpc_token: None,
        data_dir: "./data".into(),
        cors_allowed_origin: None,
        api_public_url: "http://localhost:8081".into(),
        frontend_url: "http://localhost:5173".into(),
    }
}

fn test_state(db: Option<sqlx::PgPool>) -> AppState {
    AppState {
        db,
        config: test_config(),
        rate_limiter: std::sync::Arc::new(integrateur_api::rate_limit::RateLimiter::new(1000, 60)),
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
    let app = test_app!(test_state(None));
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
    let app = test_app!(test_state(None));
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
    let app = test_app!(test_state(Some(pool.clone())));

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

/// Mot de passe oublié : demande (sans énumération de comptes) → jeton à usage
/// unique → nouveau mot de passe utilisable, sessions révoquées.
#[actix_web::test]
async fn forgot_and_reset_password() {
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

    let email = format!("reset-{}@integrateur.test", uuid::Uuid::new_v4().simple());
    let app = test_app!(test_state(Some(pool.clone())));

    let req = test::TestRequest::post()
        .uri("/api/auth/register")
        .set_json(json!({ "email": email, "password": "motdepasse42fort" }))
        .to_request();
    let res = test::call_service(&app, req).await;
    assert_eq!(res.status(), 201, "register");
    let body: Value = test::read_body_json(res).await;
    let refresh = body["refresh_token"].as_str().unwrap().to_string();

    // Adresse inconnue : même réponse (pas d'énumération de comptes)
    let req = test::TestRequest::post()
        .uri("/api/auth/forgot-password")
        .set_json(json!({ "email": "inconnu@integrateur.test" }))
        .to_request();
    let res = test::call_service(&app, req).await;
    assert_eq!(res.status(), 204, "email inconnu → 204");

    // Demande réelle : un jeton actif est créé
    let req = test::TestRequest::post()
        .uri("/api/auth/forgot-password")
        .set_json(json!({ "email": email }))
        .to_request();
    let res = test::call_service(&app, req).await;
    assert_eq!(res.status(), 204, "demande de réinitialisation");
    let (pending,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM password_resets r JOIN users u ON u.id = r.user_id
         WHERE u.email = $1 AND r.used_at IS NULL AND r.expires_at > now()",
    )
    .bind(&email)
    .fetch_one(&pool)
    .await
    .expect("compte des jetons");
    assert_eq!(pending, 1, "un seul lien actif");

    // Le jeton en clair n'est pas lisible en base : on en pose un connu.
    let token = uuid::Uuid::new_v4().simple().to_string();
    let token_hash: String = {
        use sha2::{Digest, Sha256};
        Sha256::digest(token.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    };
    sqlx::query(
        "INSERT INTO password_resets (user_id, token_hash, expires_at)
         SELECT id, $2, now() + interval '1 hour' FROM users WHERE email = $1",
    )
    .bind(&email)
    .bind(&token_hash)
    .execute(&pool)
    .await
    .expect("jeton de test");

    // Mot de passe trop faible : refusé, le jeton reste utilisable
    let req = test::TestRequest::post()
        .uri("/api/auth/reset-password")
        .set_json(json!({ "token": token, "password": "court" }))
        .to_request();
    let res = test::call_service(&app, req).await;
    assert_eq!(res.status(), 400, "politique de mot de passe appliquée");

    let req = test::TestRequest::post()
        .uri("/api/auth/reset-password")
        .set_json(json!({ "token": token, "password": "nouveaumotdepasse7" }))
        .to_request();
    let res = test::call_service(&app, req).await;
    assert_eq!(res.status(), 204, "réinitialisation");

    // Jeton à usage unique
    let req = test::TestRequest::post()
        .uri("/api/auth/reset-password")
        .set_json(json!({ "token": token, "password": "encoreunautre42" }))
        .to_request();
    let res = test::call_service(&app, req).await;
    assert_eq!(res.status(), 400, "jeton déjà consommé");

    // Les sessions ouvertes sont tombées
    let req = test::TestRequest::post()
        .uri("/api/auth/refresh")
        .set_json(json!({ "refresh_token": refresh }))
        .to_request();
    let res = test::call_service(&app, req).await;
    assert_eq!(res.status(), 401, "sessions révoquées");

    // L'ancien mot de passe ne fonctionne plus, le nouveau oui
    let req = test::TestRequest::post()
        .uri("/api/auth/login")
        .set_json(json!({ "email": email, "password": "motdepasse42fort" }))
        .to_request();
    let res = test::call_service(&app, req).await;
    assert_eq!(res.status(), 401, "ancien mot de passe rejeté");

    let req = test::TestRequest::post()
        .uri("/api/auth/login")
        .set_json(json!({ "email": email, "password": "nouveaumotdepasse7" }))
        .to_request();
    let res = test::call_service(&app, req).await;
    assert_eq!(res.status(), 200, "nouveau mot de passe accepté");
}
