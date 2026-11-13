//! Client gRPC vers borderflow-engine (FT-05).

use serde_json::Value;
use tonic::metadata::MetadataValue;
use tonic::transport::Channel;
use tonic::Request;

use crate::engine_tls;
use crate::error::AppError;

pub mod pb {
    tonic::include_proto!("borderflow.engine.v1");
}

use pb::engine_service_client::EngineServiceClient;
use pb::{
    CancelEvalRequest, CancelExecutionRequest, EvalRequest, ExecuteRequest, HealthRequest,
    ResourceLimits,
};

#[derive(Clone)]
pub struct EngineClient {
    url: String,
    token: String,
}

impl EngineClient {
    pub fn from_env() -> Result<Self, AppError> {
        let url = std::env::var("ENGINE_GRPC_URL")
            .unwrap_or_else(|_| "http://127.0.0.1:50051".into());
        let token = crate::boot_secrets::try_resolve_engine_auth_token()
            .map_err(|e| AppError::BadRequest(e))?;
        if token.is_empty() {
            return Err(AppError::BadRequest("ENGINE_AUTH_TOKEN vide".into()));
        }
        Ok(Self { url, token })
    }

    async fn connect(&self) -> Result<EngineServiceClient<Channel>, AppError> {
        let channel = engine_tls::connect_channel(&self.url).await?;
        Ok(EngineServiceClient::new(channel))
    }

    fn authed<T>(&self, msg: T) -> Result<Request<T>, AppError> {
        let mut req = Request::new(msg);
        let meta = MetadataValue::try_from(self.token.as_str())
            .map_err(|_| AppError::BadRequest("ENGINE_AUTH_TOKEN invalide".into()))?;
        req.metadata_mut().insert("x-engine-token", meta);
        Ok(req)
    }

    pub async fn health(&self) -> Result<(bool, bool, bool), AppError> {
        let mut client = self.connect().await?;
        let req = self.authed(HealthRequest {})?;
        let resp = client
            .health_check(req)
            .await
            .map_err(|e| AppError::BadRequest(format!("engine health : {e}")))?
            .into_inner();
        Ok((resp.js_ready, resp.python_ready, resp.rust_ready))
    }

    pub async fn eval(
        &self,
        language: &str,
        mode: &str,
        source: &str,
        rows: &[Value],
    ) -> Result<Value, AppError> {
        self.eval_with_id(language, mode, source, rows, "").await
    }

    pub async fn eval_with_id(
        &self,
        language: &str,
        mode: &str,
        source: &str,
        rows: &[Value],
        eval_id: &str,
    ) -> Result<Value, AppError> {
        let mut client = self.connect().await?;
        let rows_json = serde_json::to_string(rows)
            .map_err(|e| AppError::BadRequest(format!("rows_json : {e}")))?;
        let req = self.authed(EvalRequest {
            language: language.into(),
            mode: mode.into(),
            source: source.into(),
            headers: vec![],
            rows_json,
            limits: Some(ResourceLimits {
                fuel: 0,
                max_memory_mb: 256,
            }),
            eval_id: eval_id.into(),
        })?;
        let resp = client
            .eval_user_code(req)
            .await
            .map_err(|e| AppError::BadRequest(format!("engine eval : {e}")))?
            .into_inner();
        if !resp.ok {
            return Err(AppError::BadRequest(if resp.error.is_empty() {
                "échec script engine".into()
            } else {
                resp.error
            }));
        }
        serde_json::from_str(&resp.result_json)
            .map_err(|e| AppError::BadRequest(format!("résultat engine illisible : {e}")))
    }

    pub async fn cancel_eval(&self, eval_id: &str) -> Result<bool, AppError> {
        let mut client = self.connect().await?;
        let req = self.authed(CancelEvalRequest {
            eval_id: eval_id.into(),
        })?;
        let resp = client
            .cancel_eval(req)
            .await
            .map_err(|e| AppError::BadRequest(format!("engine cancel : {e}")))?
            .into_inner();
        Ok(resp.cancelled)
    }

    /// Exécute un graphe trivial côté engine ; retourne le dernier event terminal.
    pub async fn execute_pipeline(
        &self,
        execution_id: &str,
        graph_json: &str,
    ) -> Result<pb::ExecutionEvent, AppError> {
        let mut client = self.connect().await?;
        let req = self.authed(ExecuteRequest {
            execution_id: execution_id.into(),
            graph_json: graph_json.into(),
            limits: Some(ResourceLimits {
                fuel: 0,
                max_memory_mb: 256,
            }),
        })?;
        let mut stream = client
            .execute_pipeline(req)
            .await
            .map_err(|e| AppError::BadRequest(format!("engine execute : {e}")))?
            .into_inner();
        let mut last = None;
        while let Some(ev) = stream
            .message()
            .await
            .map_err(|e| AppError::BadRequest(format!("engine stream : {e}")))?
        {
            last = Some(ev);
        }
        last.ok_or_else(|| AppError::BadRequest("engine : aucun event".into()))
    }

    pub async fn cancel_execution(&self, execution_id: &str) -> Result<bool, AppError> {
        let mut client = self.connect().await?;
        let req = self.authed(CancelExecutionRequest {
            execution_id: execution_id.into(),
        })?;
        let resp = client
            .cancel_execution(req)
            .await
            .map_err(|e| AppError::BadRequest(format!("engine cancel exec : {e}")))?
            .into_inner();
        Ok(resp.cancelled)
    }
}
