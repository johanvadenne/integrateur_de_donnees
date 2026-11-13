//! BorderFlow engine — gRPC + Wasmtime (FT-05).

mod auth;
mod boot_secrets;
mod cancel;
mod grpc;
mod pipeline;
mod runtime;
mod scripts;
mod tls;

pub mod pb {
    tonic::include_proto!("borderflow.engine.v1");
}

use std::sync::Arc;

use cancel::CancelRegistry;
use grpc::EngineServer;
use pb::engine_service_server::EngineServiceServer;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env().add_directive("info".parse()?))
        .init();

    runtime::smoke_test()?;
    tracing::info!(
        js = scripts::js_ready(),
        python = scripts::python_ready(),
        rust = scripts::rust_ready(),
        "Wasmtime OK"
    );

    let auth_token = boot_secrets::resolve_engine_auth_token();
    let addr: std::net::SocketAddr = std::env::var("ENGINE_GRPC_ADDR")
        .unwrap_or_else(|_| "127.0.0.1:50051".into())
        .parse()?;

    let svc = EngineServiceServer::new(EngineServer {
        auth_token,
        cancels: Arc::new(CancelRegistry::new()),
    });

    let tls = tls::load_server_tls_from_env()?;
    let mut builder = tonic::transport::Server::builder();
    if let Some(tls_cfg) = tls {
        builder = builder.tls_config(tls_cfg)?;
        tracing::info!("BorderFlow engine listening on {addr} (mTLS)");
    } else {
        tracing::info!("BorderFlow engine listening on {addr} (plaintext + token)");
    }
    builder.add_service(svc).serve(addr).await?;
    Ok(())
}
