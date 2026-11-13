//! Implémentation EngineService (FT-05 / P2).

use std::pin::Pin;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;
use tokio_stream::Stream;
use tonic::{Request, Response, Status};

use crate::auth;
use crate::cancel::CancelRegistry;
use crate::pipeline::{self, PipelineEvent};
use crate::runtime;
use crate::scripts;
use crate::pb::engine_service_server::EngineService;
use crate::pb::{
    CancelEvalRequest, CancelEvalResponse, CancelExecutionRequest, CancelExecutionResponse,
    EvalRequest, EvalResponse, ExecuteRequest, ExecutionEvent, HealthRequest, HealthResponse,
    LogEntry, NodeCompleted, NodeFailed, NodeStarted, PipelineCompleted, PipelineFailed,
};

pub struct EngineServer {
    pub auth_token: String,
    pub cancels: Arc<CancelRegistry>,
}

type EventStream = Pin<Box<dyn Stream<Item = Result<ExecutionEvent, Status>> + Send + 'static>>;

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn to_proto_event(execution_id: &str, ev: PipelineEvent) -> ExecutionEvent {
    let mut out = ExecutionEvent {
        execution_id: execution_id.to_string(),
        timestamp_ms: now_ms(),
        event: None,
    };
    out.event = Some(match ev {
        PipelineEvent::NodeStarted { node_id, node_type } => {
            crate::pb::execution_event::Event::NodeStarted(NodeStarted { node_id, node_type })
        }
        PipelineEvent::NodeCompleted {
            node_id,
            duration_ms,
            rows_out,
        } => crate::pb::execution_event::Event::NodeCompleted(NodeCompleted {
            node_id,
            duration_ms,
            rows_out,
        }),
        PipelineEvent::NodeFailed {
            node_id,
            error_message,
        } => crate::pb::execution_event::Event::NodeFailed(NodeFailed {
            node_id,
            error_message,
        }),
        PipelineEvent::Log {
            node_id,
            level,
            message,
        } => crate::pb::execution_event::Event::LogEntry(LogEntry {
            node_id,
            level,
            message,
        }),
        PipelineEvent::Completed {
            duration_ms,
            rows_processed,
            output_json,
        } => crate::pb::execution_event::Event::Completed(PipelineCompleted {
            duration_ms,
            rows_processed,
            output_json,
        }),
        PipelineEvent::Failed {
            error_message,
            cancelled,
        } => crate::pb::execution_event::Event::Failed(PipelineFailed {
            error_message,
            cancelled,
        }),
    });
    out
}

#[tonic::async_trait]
impl EngineService for EngineServer {
    type ExecutePipelineStream = EventStream;

    async fn health_check(
        &self,
        request: Request<HealthRequest>,
    ) -> Result<Response<HealthResponse>, Status> {
        auth::check_request_token(&request, &self.auth_token)?;
        Ok(Response::new(HealthResponse {
            ok: true,
            version: env!("CARGO_PKG_VERSION").into(),
            js_ready: scripts::js_ready(),
            python_ready: scripts::python_ready(),
            rust_ready: scripts::rust_ready(),
        }))
    }

    async fn eval_user_code(
        &self,
        request: Request<EvalRequest>,
    ) -> Result<Response<EvalResponse>, Status> {
        auth::check_request_token(&request, &self.auth_token)?;
        let req = request.into_inner();
        let rows: Vec<Value> = if req.rows_json.trim().is_empty() {
            Vec::new()
        } else {
            serde_json::from_str(&req.rows_json).map_err(|e| {
                Status::invalid_argument(format!("rows_json invalide : {e}"))
            })?
        };
        let (fuel, mem) = match req.limits {
            Some(l) => (l.fuel, l.max_memory_mb),
            None => (0, 0),
        };

        let eval_id = req.eval_id.clone();
        let cancel_flag = self.cancels.begin_eval(&eval_id);
        let cancels = self.cancels.clone();
        let language = req.language.clone();
        let mode = req.mode.clone();
        let source = req.source.clone();

        let result = tokio::task::spawn_blocking(move || {
            let flag_ref = cancel_flag.as_deref();
            let out = scripts::eval_guest_cancellable(
                &language, &mode, &source, &rows, fuel, mem, flag_ref,
            );
            cancels.end_eval(&eval_id);
            out
        })
        .await
        .map_err(|e| Status::internal(format!("join eval : {e}")))?;

        match result {
            Ok(value) => Ok(Response::new(EvalResponse {
                ok: true,
                error: String::new(),
                result_json: value.to_string(),
            })),
            Err(e) => Ok(Response::new(EvalResponse {
                ok: false,
                error: e.to_string(),
                result_json: String::new(),
            })),
        }
    }

    async fn cancel_eval(
        &self,
        request: Request<CancelEvalRequest>,
    ) -> Result<Response<CancelEvalResponse>, Status> {
        auth::check_request_token(&request, &self.auth_token)?;
        let eval_id = request.into_inner().eval_id;
        let engine = runtime::shared_engine()
            .map_err(|e| Status::internal(e.to_string()))?;
        let cancelled = self.cancels.cancel_eval(&eval_id, engine);
        Ok(Response::new(CancelEvalResponse { cancelled }))
    }

    async fn execute_pipeline(
        &self,
        request: Request<ExecuteRequest>,
    ) -> Result<Response<Self::ExecutePipelineStream>, Status> {
        auth::check_request_token(&request, &self.auth_token)?;
        let req = request.into_inner();
        let execution_id = if req.execution_id.trim().is_empty() {
            uuid_like()
        } else {
            req.execution_id
        };
        let (fuel, mem) = match req.limits {
            Some(l) => (l.fuel, l.max_memory_mb),
            None => (0, 0),
        };
        let graph_json = req.graph_json;
        let cancel_flag = self.cancels.begin_execution(&execution_id);
        let cancels = self.cancels.clone();
        let exec_id_end = execution_id.clone();

        let (tx, rx) = mpsc::channel::<Result<ExecutionEvent, Status>>(64);
        let exec_id = execution_id.clone();

        tokio::task::spawn_blocking(move || {
            let tx2 = tx.clone();
            let emit = |ev: PipelineEvent| {
                let proto = to_proto_event(&exec_id, ev);
                let _ = tx2.blocking_send(Ok(proto));
            };
            if let Err(e) = pipeline::run_pipeline(&graph_json, fuel, mem, &cancel_flag, emit) {
                let _ = tx.blocking_send(Ok(to_proto_event(
                    &exec_id,
                    PipelineEvent::Failed {
                        error_message: e.to_string(),
                        cancelled: cancel_flag.load(std::sync::atomic::Ordering::SeqCst),
                    },
                )));
            }
            cancels.end_execution(&exec_id_end);
        });

        let stream: EventStream = Box::pin(ReceiverStream::new(rx));
        Ok(Response::new(stream))
    }

    async fn cancel_execution(
        &self,
        request: Request<CancelExecutionRequest>,
    ) -> Result<Response<CancelExecutionResponse>, Status> {
        auth::check_request_token(&request, &self.auth_token)?;
        let execution_id = request.into_inner().execution_id;
        let engine = runtime::shared_engine()
            .map_err(|e| Status::internal(e.to_string()))?;
        let cancelled = self.cancels.cancel_execution(&execution_id, engine);
        Ok(Response::new(CancelExecutionResponse { cancelled }))
    }
}

fn uuid_like() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let t = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("exec-{t}")
}
