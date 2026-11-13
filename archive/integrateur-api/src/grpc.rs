//! Client gRPC vers le moteur d'exécution (T-035).
//! Auth : jeton partagé `ENGINE_GRPC_TOKEN` (SC1) injecté en metadata `authorization`.
//! Callers: executor, connections, health, debug, scheduler, executions.
//! Pas de schéma SQL. Instruction user: « ok tu peux maintenant continuer ».

/// Code généré depuis proto/engine.proto (copie synchronisée depuis integrateur-engine).
pub mod proto {
    // Lint émis dans le code généré par prost (oneof DebugCommand), hors de notre contrôle
    #![allow(clippy::large_enum_variant)]
    tonic::include_proto!("integrateur.engine.v1");
}

use proto::engine_service_client::EngineServiceClient;
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;
use tonic::metadata::MetadataValue;
use tonic::transport::Channel;
use tonic::Request;

use crate::errors::AppError;

/// Ouvre une connexion (lazy) vers le moteur.
pub async fn engine_client(url: &str) -> Result<EngineServiceClient<Channel>, AppError> {
    EngineServiceClient::connect(url.to_string())
        .await
        .map_err(|e| AppError::Engine(format!("connexion au moteur impossible : {e}")))
}

fn with_token<T>(mut req: Request<T>, token: Option<&str>) -> Result<Request<T>, AppError> {
    if let Some(t) = token.filter(|s| !s.is_empty()) {
        let value = MetadataValue::try_from(format!("Bearer {t}"))
            .map_err(|e| AppError::Engine(format!("ENGINE_GRPC_TOKEN invalide : {e}")))?;
        req.metadata_mut().insert("authorization", value);
    }
    Ok(req)
}

/// Interroge la santé du moteur.
pub async fn engine_health(
    url: &str,
    token: Option<&str>,
) -> Result<proto::HealthResponse, AppError> {
    let mut client = engine_client(url).await?;
    let response = client
        .health_check(with_token(Request::new(proto::Empty {}), token)?)
        .await
        .map_err(|e| AppError::Engine(format!("health check moteur : {e}")))?;
    Ok(response.into_inner())
}

/// Soumet une exécution et retourne le flux d'événements (T-042).
pub async fn execute_pipeline(
    url: &str,
    token: Option<&str>,
    request: proto::ExecuteRequest,
) -> Result<tonic::Streaming<proto::ExecutionEvent>, AppError> {
    let mut client = engine_client(url).await?;
    let response = client
        .execute_pipeline(with_token(Request::new(request), token)?)
        .await
        .map_err(|e| AppError::Engine(format!("soumission au moteur : {e}")))?;
    Ok(response.into_inner())
}

/// Ouvre une session de debug bidirectionnelle (T-095) : le canal `outbound`
/// porte les `DebugCommand` (DebugStart puis Step/Continue/Stop), le flux
/// retourné porte les `DebugEvent`.
pub async fn debug_pipeline(
    url: &str,
    token: Option<&str>,
    outbound: mpsc::Receiver<proto::DebugCommand>,
) -> Result<tonic::Streaming<proto::DebugEvent>, AppError> {
    let mut client = engine_client(url).await?;
    let stream = ReceiverStream::new(outbound);
    let response = client
        .debug_pipeline(with_token(Request::new(stream), token)?)
        .await
        .map_err(|e| AppError::Engine(format!("session debug : {e}")))?;
    Ok(response.into_inner())
}

/// Teste une connexion via le moteur (joignabilité + authentification).
/// `connection_json` = { "config": {…}, "credentials": {…} } déchiffré.
pub async fn test_connection(
    url: &str,
    token: Option<&str>,
    connector_type: &str,
    connection_json: String,
) -> Result<proto::TestConnectionResponse, AppError> {
    let mut client = engine_client(url).await?;
    let response = client
        .test_connection(with_token(
            Request::new(proto::TestConnectionRequest {
                connector_type: connector_type.to_string(),
                connection_json,
            }),
            token,
        )?)
        .await
        .map_err(|e| AppError::Engine(format!("test de connexion : {e}")))?;
    Ok(response.into_inner())
}

/// Sonde un trigger connecteur : le moteur détecte les nouveaux éléments
/// (fichiers, mails, messages) depuis le curseur donné.
pub async fn poll_trigger(
    url: &str,
    token: Option<&str>,
    source: &str,
    connection_json: String,
    config_json: String,
    cursor: String,
) -> Result<proto::PollTriggerResponse, AppError> {
    let mut client = engine_client(url).await?;
    let response = client
        .poll_trigger(with_token(
            Request::new(proto::PollTriggerRequest {
                source: source.to_string(),
                connection_json,
                config_json,
                cursor,
            }),
            token,
        )?)
        .await
        .map_err(|e| AppError::Engine(format!("sonde de trigger : {e}")))?;
    Ok(response.into_inner())
}

/// Introspecte une connexion : liste tables / vues / procédures / colonnes.
pub async fn introspect_connection(
    url: &str,
    token: Option<&str>,
    connector_type: &str,
    connection_json: String,
) -> Result<proto::IntrospectResponse, AppError> {
    let mut client = engine_client(url).await?;
    let response = client
        .introspect_connection(with_token(
            Request::new(proto::IntrospectRequest {
                connector_type: connector_type.to_string(),
                connection_json,
            }),
            token,
        )?)
        .await
        .map_err(|e| AppError::Engine(format!("introspection : {e}")))?;
    Ok(response.into_inner())
}

/// Demande l'annulation d'une exécution en cours.
pub async fn cancel_execution(
    url: &str,
    token: Option<&str>,
    execution_id: &str,
) -> Result<proto::CancelResponse, AppError> {
    let mut client = engine_client(url).await?;
    let response = client
        .cancel_execution(with_token(
            Request::new(proto::CancelRequest {
                execution_id: execution_id.to_string(),
            }),
            token,
        )?)
        .await
        .map_err(|e| AppError::Engine(format!("annulation : {e}")))?;
    Ok(response.into_inner())
}
