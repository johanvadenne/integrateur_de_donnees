//! Serveur gRPC du moteur (T-034) : ExecutePipeline (streaming),
//! CancelExecution, HealthCheck. Debug et AOT arrivent aux sprints suivants.

pub mod proto {
    // Lint émis dans le code généré par prost (oneof DebugCommand), hors de notre contrôle
    #![allow(clippy::large_enum_variant)]
    tonic::include_proto!("integrateur.engine.v1");
}

use std::collections::{HashMap, HashSet};
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;
use tokio_stream::Stream;
use tokio_util::sync::CancellationToken;
use tonic::service::interceptor::InterceptedService;
use tonic::service::Interceptor;
use tonic::{Request, Response, Status, Streaming};

use crate::config::EngineConfig;
use crate::orchestrator::{self, RunOptions};
use crate::template::Template;
use proto::engine_service_server::{EngineService, EngineServiceServer};

/// SC1 : si `ENGINE_GRPC_TOKEN` est défini, exige `authorization: Bearer <token>`.
/// Callers: main→engine_service. Pas de schéma SQL.
/// Instruction user: « ok tu peux maintenant continuer ».
#[derive(Clone)]
pub struct SharedTokenInterceptor {
    expected: Option<String>,
}

impl Interceptor for SharedTokenInterceptor {
    fn call(&mut self, req: Request<()>) -> Result<Request<()>, Status> {
        let Some(expected) = &self.expected else {
            return Ok(req);
        };
        let presented = req
            .metadata()
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        let bearer = format!("Bearer {expected}");
        if presented == expected || presented == bearer {
            Ok(req)
        } else {
            Err(Status::unauthenticated("jeton moteur manquant ou invalide"))
        }
    }
}

/// Construit les options d'exécution depuis une `ExecuteRequest` (partagé par
/// l'exécution normale et le debug).
fn build_options(req: proto::ExecuteRequest, config: &EngineConfig) -> RunOptions {
    let limits = req.limits.unwrap_or_default();
    RunOptions {
        execution_id: req.execution_id,
        variables: req.variables,
        max_execution_time_s: if limits.max_execution_time_s > 0 {
            limits.max_execution_time_s
        } else {
            config.default_max_execution_time_s
        },
        max_parallel_branches: if limits.max_parallel_branches > 0 {
            limits.max_parallel_branches
        } else {
            4
        },
        max_memory_mb: if limits.max_memory_mb > 0 {
            limits.max_memory_mb
        } else {
            config.default_max_memory_mb
        },
        data_dir: config.data_dir.clone(),
        js_runtime_wasm: config.js_runtime_wasm.clone(),
        py_runtime_wasm: config.py_runtime_wasm.clone(),
        connections: req.connections,
        plugins: req.plugins,
        sub_templates: req.sub_templates,
        // Capture d'entrée uniquement en « jusqu'ici » : en mode nœud seul,
        // l'entrée est le jeu fourni — la mémoriser écraserait la capture
        // des vraies données amont.
        target_node_id: if req.target_input_json.is_empty() {
            req.target_node_id
        } else {
            String::new()
        },
        dry_run: req.dry_run,
        verbosity: req.verbosity,
        checkpoint_enabled: limits.checkpoint_enabled,
        resume: req.resume,
    }
}

/// Exécution partielle (« exécuter ce nœud ») : réduit le graphe selon la
/// cible demandée — jeu de données fourni ⇒ nœud seul, sinon ancêtres + cible.
/// Erreur (String) → invalid_argument au point d'appel.
fn apply_target(template: &mut Template, req: &proto::ExecuteRequest) -> Result<(), String> {
    if req.target_node_id.is_empty() {
        return Ok(());
    }
    if req.target_input_json.is_empty() {
        template
            .prune_to(&req.target_node_id)
            .map_err(|e| e.to_string())
    } else {
        let rows: Vec<serde_json::Value> = serde_json::from_str(&req.target_input_json)
            .map_err(|e| format!("target_input_json : tableau JSON attendu ({e})"))?;
        template
            .solo_with_input(&req.target_node_id, rows)
            .map_err(|e| e.to_string())
    }
}

pub fn engine_service(
    config: EngineConfig,
) -> InterceptedService<EngineServiceServer<EngineServiceImpl>, SharedTokenInterceptor> {
    let expected = config.grpc_token.clone();
    EngineServiceServer::with_interceptor(
        EngineServiceImpl {
            config,
            running: Arc::new(Mutex::new(HashMap::new())),
        },
        SharedTokenInterceptor { expected },
    )
}

pub struct EngineServiceImpl {
    config: EngineConfig,
    /// Exécutions en cours → jeton d'annulation (T-042 cancel)
    running: Arc<Mutex<HashMap<String, CancellationToken>>>,
}

type EventStream<T> = Pin<Box<dyn Stream<Item = Result<T, Status>> + Send>>;

#[tonic::async_trait]
impl EngineService for EngineServiceImpl {
    type ExecutePipelineStream = EventStream<proto::ExecutionEvent>;
    type DebugPipelineStream = EventStream<proto::DebugEvent>;

    async fn execute_pipeline(
        &self,
        request: Request<proto::ExecuteRequest>,
    ) -> Result<Response<Self::ExecutePipelineStream>, Status> {
        let req = request.into_inner();
        if req.execution_id.is_empty() {
            return Err(Status::invalid_argument("execution_id requis"));
        }
        let mut template = Template::parse(&req.template_json)
            .map_err(|e| Status::invalid_argument(e.to_string()))?;
        apply_target(&mut template, &req).map_err(Status::invalid_argument)?;
        let opts = build_options(req, &self.config);

        let cancel = CancellationToken::new();
        self.running
            .lock()
            .expect("mutex sain")
            .insert(opts.execution_id.clone(), cancel.clone());

        let (tx, rx) = mpsc::channel(256);
        let running = self.running.clone();
        let execution_id = opts.execution_id.clone();
        tokio::spawn(async move {
            tracing::info!("exécution {execution_id} démarrée");
            orchestrator::run(template, opts, tx, cancel).await;
            running.lock().expect("mutex sain").remove(&execution_id);
            tracing::info!("exécution {execution_id} terminée");
        });

        let stream = ReceiverStream::new(rx).map(Ok);
        Ok(Response::new(Box::pin(stream)))
    }

    async fn cancel_execution(
        &self,
        request: Request<proto::CancelRequest>,
    ) -> Result<Response<proto::CancelResponse>, Status> {
        let execution_id = request.into_inner().execution_id;
        let token = self
            .running
            .lock()
            .expect("mutex sain")
            .get(&execution_id)
            .cloned();
        match token {
            Some(token) => {
                token.cancel();
                Ok(Response::new(proto::CancelResponse {
                    cancelled: true,
                    message: format!("exécution {execution_id} annulée"),
                }))
            }
            None => Ok(Response::new(proto::CancelResponse {
                cancelled: false,
                message: format!("exécution {execution_id} inconnue ou déjà terminée"),
            })),
        }
    }

    async fn health_check(
        &self,
        _request: Request<proto::Empty>,
    ) -> Result<Response<proto::HealthResponse>, Status> {
        let running = self.running.lock().expect("mutex sain").len() as u32;
        Ok(Response::new(proto::HealthResponse {
            healthy: true,
            engine_version: env!("CARGO_PKG_VERSION").to_string(),
            wasmtime_version: "embedded".to_string(),
            running_executions: running,
        }))
    }

    async fn debug_pipeline(
        &self,
        request: Request<Streaming<proto::DebugCommand>>,
    ) -> Result<Response<Self::DebugPipelineStream>, Status> {
        let mut inbound = request.into_inner();
        // Premier message : DebugStart (contient l'ExecuteRequest + points d'arrêt).
        let first = inbound
            .message()
            .await
            .map_err(|e| Status::internal(e.to_string()))?
            .ok_or_else(|| Status::invalid_argument("flux vide"))?;
        let start = match first.command {
            Some(proto::debug_command::Command::Start(s)) => s,
            _ => {
                return Err(Status::invalid_argument(
                    "premier message : DebugStart attendu",
                ))
            }
        };
        let req = start
            .request
            .ok_or_else(|| Status::invalid_argument("DebugStart.request requis"))?;
        if req.execution_id.is_empty() {
            return Err(Status::invalid_argument("execution_id requis"));
        }
        let template = Template::parse(&req.template_json)
            .map_err(|e| Status::invalid_argument(e.to_string()))?;
        let opts = build_options(req, &self.config);
        let breakpoints: HashSet<String> = start.breakpoint_node_ids.into_iter().collect();
        let watch_vars = start.watch_variables;

        let (cmd_tx, cmd_rx) = mpsc::channel::<crate::debug::DebugSignal>(16);
        let (evt_tx, evt_rx) = mpsc::channel::<proto::DebugEvent>(256);

        // Relaie les commandes suivantes (Step / Continue / Stop) vers l'exécuteur.
        tokio::spawn(async move {
            while let Ok(Some(msg)) = inbound.message().await {
                let signal = match msg.command {
                    Some(proto::debug_command::Command::Step(_)) => crate::debug::DebugSignal::Step,
                    Some(proto::debug_command::Command::Continue(_)) => {
                        crate::debug::DebugSignal::Continue
                    }
                    Some(proto::debug_command::Command::Stop(_)) => crate::debug::DebugSignal::Stop,
                    _ => continue,
                };
                if cmd_tx.send(signal).await.is_err() {
                    break;
                }
            }
        });
        tokio::spawn(crate::debug::debug_run(
            template,
            opts,
            breakpoints,
            watch_vars,
            cmd_rx,
            evt_tx,
        ));

        let stream = ReceiverStream::new(evt_rx).map(Ok);
        Ok(Response::new(Box::pin(stream)))
    }

    /// Test de connexion (bouton « Tester ») : joignabilité + authentification,
    /// borné à 15 s. Les échecs métier reviennent en `ok=false` (pas en erreur
    /// gRPC) pour que l'API relaie un message lisible.
    async fn test_connection(
        &self,
        request: Request<proto::TestConnectionRequest>,
    ) -> Result<Response<proto::TestConnectionResponse>, Status> {
        const TIMEOUT_S: u64 = 15;
        let req = request.into_inner();
        let connection: serde_json::Value = serde_json::from_str(&req.connection_json)
            .map_err(|e| Status::invalid_argument(format!("connection_json invalide : {e}")))?;
        // Même fusion que les nœuds : config < credentials.
        let connections = HashMap::from([("test".to_string(), connection)]);
        let params = crate::connectors::resolve_connection(
            &serde_json::json!({ "connection_id": "test" }),
            &connections,
        )
        .map_err(|e| Status::invalid_argument(e.to_string()))?;

        let started = std::time::Instant::now();
        let outcome = tokio::time::timeout(
            std::time::Duration::from_secs(TIMEOUT_S),
            crate::connectors::test::test_connection(
                &req.connector_type,
                &params,
                &self.config.data_dir,
            ),
        )
        .await;
        let duration_ms = started.elapsed().as_millis() as i64;

        let (ok, message) = match outcome {
            Ok(Ok(detail)) => (true, detail),
            Ok(Err(e)) => (false, e.to_string()),
            Err(_) => (false, format!("délai dépassé ({TIMEOUT_S} s) — hôte injoignable ?")),
        };
        Ok(Response::new(proto::TestConnectionResponse {
            ok,
            message,
            duration_ms,
        }))
    }

    /// Sonde d'un trigger connecteur : détection des nouveaux éléments depuis
    /// le curseur donné, bornée à 30 s. Les échecs métier reviennent en
    /// `ok=false` (message lisible), pas en erreur gRPC.
    async fn poll_trigger(
        &self,
        request: Request<proto::PollTriggerRequest>,
    ) -> Result<Response<proto::PollTriggerResponse>, Status> {
        const TIMEOUT_S: u64 = 30;
        let req = request.into_inner();
        let connection: serde_json::Value = serde_json::from_str(&req.connection_json)
            .map_err(|e| Status::invalid_argument(format!("connection_json invalide : {e}")))?;
        let mut config: serde_json::Value = serde_json::from_str(&req.config_json)
            .map_err(|e| Status::invalid_argument(format!("config_json invalide : {e}")))?;
        // Même fusion que les nœuds : connexion.config < credentials < config trigger.
        config["connection_id"] = serde_json::json!("watch");
        let connections = HashMap::from([("watch".to_string(), connection)]);
        let params = crate::connectors::resolve_connection(&config, &connections)
            .map_err(|e| Status::invalid_argument(e.to_string()))?;

        let outcome = tokio::time::timeout(
            std::time::Duration::from_secs(TIMEOUT_S),
            crate::connectors::watch::poll(&req.source, &params, &req.cursor),
        )
        .await;

        let response = match outcome {
            Ok(Ok((cursor, items))) => proto::PollTriggerResponse {
                ok: true,
                message: String::new(),
                cursor,
                items_json: serde_json::Value::Array(items).to_string(),
            },
            Ok(Err(e)) => proto::PollTriggerResponse {
                ok: false,
                message: e.to_string(),
                cursor: req.cursor,
                items_json: "[]".into(),
            },
            Err(_) => proto::PollTriggerResponse {
                ok: false,
                message: format!("délai dépassé ({TIMEOUT_S} s) — hôte injoignable ?"),
                cursor: req.cursor,
                items_json: "[]".into(),
            },
        };
        Ok(Response::new(response))
    }

    /// Introspection de schéma : liste tables/vues/procédures/colonnes d'une
    /// connexion, bornée à 30 s. Échec métier → ok=false (message lisible).
    async fn introspect_connection(
        &self,
        request: Request<proto::IntrospectRequest>,
    ) -> Result<Response<proto::IntrospectResponse>, Status> {
        const TIMEOUT_S: u64 = 30;
        let req = request.into_inner();
        let connection: serde_json::Value = serde_json::from_str(&req.connection_json)
            .map_err(|e| Status::invalid_argument(format!("connection_json invalide : {e}")))?;
        let connections = HashMap::from([("introspect".to_string(), connection)]);
        let params = crate::connectors::resolve_connection(
            &serde_json::json!({ "connection_id": "introspect" }),
            &connections,
        )
        .map_err(|e| Status::invalid_argument(e.to_string()))?;

        let outcome = tokio::time::timeout(
            std::time::Duration::from_secs(TIMEOUT_S),
            crate::connectors::introspect::introspect(
                &req.connector_type,
                &params,
                &self.config.data_dir,
            ),
        )
        .await;

        let response = match outcome {
            Ok(Ok(schema)) => proto::IntrospectResponse {
                ok: true,
                message: String::new(),
                schema_json: schema.to_string(),
            },
            Ok(Err(e)) => proto::IntrospectResponse {
                ok: false,
                message: e.to_string(),
                schema_json: "{}".into(),
            },
            Err(_) => proto::IntrospectResponse {
                ok: false,
                message: format!("délai dépassé ({TIMEOUT_S} s) — hôte injoignable ?"),
                schema_json: "{}".into(),
            },
        };
        Ok(Response::new(response))
    }

    async fn compile_pipeline(
        &self,
        _request: Request<proto::CompileRequest>,
    ) -> Result<Response<proto::CompileResponse>, Status> {
        // T-038 : précompilation AOT des scripts/plugins WASM (Sprint 5)
        Err(Status::unimplemented(
            "CompilePipeline : prévu avec les scripts WASM (Sprint 5)",
        ))
    }
}

use tokio_stream::StreamExt;
