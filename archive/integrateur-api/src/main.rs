use actix_web::{web, App, HttpServer};
use integrateur_api::{config, middleware, routes, AppState};
use tracing_actix_web::TracingLogger;

#[actix_web::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,sqlx=warn".into()),
        )
        .init();

    let config = config::AppConfig::from_env()?;

    let db = match &config.database_url {
        Some(url) => match sqlx::postgres::PgPoolOptions::new()
            .max_connections(config.db_max_connections)
            .connect(url)
            .await
        {
            Ok(pool) => {
                sqlx::migrate!("./migrations").run(&pool).await?;
                tracing::info!("connexion PostgreSQL établie, migrations appliquées");
                Some(pool)
            }
            Err(e) => {
                tracing::warn!("PostgreSQL indisponible ({e}), démarrage en mode dégradé");
                None
            }
        },
        None => {
            tracing::warn!("DATABASE_URL non définie, démarrage sans base de données");
            None
        }
    };

    let state = AppState {
        db,
        config: config.clone(),
        rate_limiter: std::sync::Arc::new(integrateur_api::rate_limit::RateLimiter::new(20, 300)),
    };

    // Déclencheurs automatiques : cron, file watcher, LISTEN/NOTIFY (T-074+)
    tokio::spawn(integrateur_api::scheduler::run(state.clone()));
    let bind_addr = (config.host.clone(), config.port);
    tracing::info!("API en écoute sur http://{}:{}", bind_addr.0, bind_addr.1);

    HttpServer::new(move || {
        App::new()
            .app_data(web::Data::new(state.clone()))
            .wrap(TracingLogger::default())
            .wrap(middleware::cors(&state.config))
            .configure(routes::configure)
    })
    .bind(bind_addr)?
    .run()
    .await?;

    Ok(())
}
