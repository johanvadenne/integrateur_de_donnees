mod checkpoint;
mod config;
mod connectors;
mod debug;
mod expr;
mod grpc;
mod nodes;
mod orchestrator;
mod parsers;
mod plugins;
mod runtime;
mod scripts;
mod ssrf;
mod template;
mod transform;
mod vars;

use tonic::transport::Server;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    let config = config::EngineConfig::from_env()?;

    // Test de fumée du runtime : compile et exécute un module trivial avec fuel
    runtime::smoke_test()?;
    tracing::info!("runtime Wasmtime opérationnel");

    let addr = format!("{}:{}", config.host, config.port).parse()?;
    tracing::info!("moteur gRPC en écoute sur {addr}");

    Server::builder()
        .add_service(grpc::engine_service(config))
        .serve(addr)
        .await?;

    Ok(())
}
