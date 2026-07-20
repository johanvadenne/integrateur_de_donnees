//! Client gRPC vers le moteur d'exécution (T-035).

/// Code généré depuis proto/engine.proto (copie synchronisée depuis integrateur-engine).
pub mod proto {
    // Lint émis dans le code généré par prost (oneof DebugCommand), hors de notre contrôle
    #![allow(clippy::large_enum_variant)]
    tonic::include_proto!("integrateur.engine.v1");
}

use proto::engine_service_client::EngineServiceClient;
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;
use tonic::transport::Channel;
use tonic::Request;

use crate::errors::AppError;

/// Ouvre une connexion (lazy) vers le moteur.
pub async fn engine_client(url: &str) -> Result<EngineServiceClient<Channel>, AppError> {
    EngineServiceClient::connect(url.to_string())
        .await
        .map_err(|e| AppError::Engine(format!("connexion au moteur impossible : {e}")))
}

/// Interroge la santé du moteur.
pub async fn engine_health(url: &str) -> Result<proto::HealthResponse, AppError> {
    let mut client = engine_client(url).await?;
    let response = client
        .health_check(proto::Empty {})
        .await
        .map_err(|e| AppError::Engine(format!("health check moteur : {e}")))?;
    Ok(response.into_inner())
}

/// Soumet une exécution et retourne le flux d'événements (T-042).
pub async fn execute_pipeline(
    url: &str,
    request: proto::ExecuteRequest,
) -> Result<tonic::Streaming<proto::ExecutionEvent>, AppError> {
    let mut client = engine_client(url).await?;
    let response = client
        .execute_pipeline(request)
        .await
        .map_err(|e| AppError::Engine(format!("soumission au moteur : {e}")))?;
    Ok(response.into_inner())
}

/// Ouvre une session de debug bidirectionnelle (T-095) : le canal `outbound`
/// porte les `DebugCommand` (DebugStart puis Step/Continue/Stop), le flux
/// retourné porte les `DebugEvent`.
pub async fn debug_pipeline(
    url: &str,
    outbound: mpsc::Receiver<proto::DebugCommand>,
) -> Result<tonic::Streaming<proto::DebugEvent>, AppError> {
    let mut client = engine_client(url).await?;
    let stream = ReceiverStream::new(outbound);
    let response = client
        .debug_pipeline(Request::new(stream))
        .await
        .map_err(|e| AppError::Engine(format!("session debug : {e}")))?;
    Ok(response.into_inner())
}

/// Teste une connexion via le moteur (joignabilité + authentification).
/// `connection_json` = { "config": {…}, "credentials": {…} } déchiffré.
pub async fn test_connection(
    url: &str,
    connector_type: &str,
    connection_json: String,
) -> Result<proto::TestConnectionResponse, AppError> {
    let mut client = engine_client(url).await?;
    let response = client
        .test_connection(proto::TestConnectionRequest {
            connector_type: connector_type.to_string(),
            connection_json,
        })
        .await
        .map_err(|e| AppError::Engine(format!("test de connexion : {e}")))?;
    Ok(response.into_inner())
}

/// Sonde un trigger connecteur : le moteur détecte les nouveaux éléments
/// (fichiers, mails, messages) depuis le curseur donné.
pub async fn poll_trigger(
    url: &str,
    source: &str,
    connection_json: String,
    config_json: String,
    cursor: String,
) -> Result<proto::PollTriggerResponse, AppError> {
    let mut client = engine_client(url).await?;
    let response = client
        .poll_trigger(proto::PollTriggerRequest {
            source: source.to_string(),
            connection_json,
            config_json,
            cursor,
        })
        .await
        .map_err(|e| AppError::Engine(format!("sonde de trigger : {e}")))?;
    Ok(response.into_inner())
}

/// Introspecte une connexion : liste tables / vues / procédures / colonnes.
pub async fn introspect_connection(
    url: &str,
    connector_type: &str,
    connection_json: String,
) -> Result<proto::IntrospectResponse, AppError> {
    let mut client = engine_client(url).await?;
    let response = client
        .introspect_connection(proto::IntrospectRequest {
            connector_type: connector_type.to_string(),
            connection_json,
        })
        .await
        .map_err(|e| AppError::Engine(format!("introspection : {e}")))?;
    Ok(response.into_inner())
}

/// Demande l'annulation d'une exécution en cours.
pub async fn cancel_execution(
    url: &str,
    execution_id: &str,
) -> Result<proto::CancelResponse, AppError> {
    let mut client = engine_client(url).await?;
    let response = client
        .cancel_execution(proto::CancelRequest {
            execution_id: execution_id.to_string(),
        })
        .await
        .map_err(|e| AppError::Engine(format!("annulation : {e}")))?;
    Ok(response.into_inner())
}
