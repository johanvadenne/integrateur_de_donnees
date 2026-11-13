//! Pont WebSocket pour le debug pas-à-pas (T-095/096). Le navigateur ne peut
//! pas parler gRPC : l'API relaie le flux bidirectionnel `DebugPipeline` du
//! moteur sur une WebSocket. Auth par jeton en query (une WS ne porte pas
//! d'en-tête Authorization).

use std::collections::HashMap;

use actix_web::{web, HttpRequest, HttpResponse};
use futures_util::StreamExt;
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::auth::jwt;
use crate::grpc::proto;
use crate::rbac::{self, WsRole};
use crate::AppState;

#[derive(Deserialize)]
pub struct DebugQuery {
    pub access_token: String,
    pub version: Option<i32>,
}

/// Premier message du client : paramètres de la session.
#[derive(Deserialize, Default)]
struct StartParams {
    #[serde(default)]
    breakpoints: Vec<String>,
    #[serde(default)]
    watch: Vec<String>,
    #[serde(default)]
    variables: HashMap<String, String>,
}

#[derive(Deserialize)]
struct ClientCommand {
    cmd: String,
}

/// GET /api/templates/{id}/debug (WebSocket).
pub async fn debug_ws(
    req: HttpRequest,
    body: web::Payload,
    path: web::Path<Uuid>,
    query: web::Query<DebugQuery>,
    state: web::Data<AppState>,
) -> Result<HttpResponse, actix_web::Error> {
    let template_id = path.into_inner();

    // Auth + RBAC workspace (SB1) — debug expose I/O réel, ACL seule insuffisante.
    // Route: GET /api/templates/{id}/debug. Tables: user_workspaces.
    // Instruction user: « ok tu peux maintenant continuer ».
    let claims = jwt::verify(&state.config.jwt_secret, &query.access_token)
        .map_err(|_| actix_web::error::ErrorUnauthorized("token invalide"))?;
    let pool = state
        .pool()
        .map_err(actix_web::error::ErrorInternalServerError)?;
    rbac::require_template_ws(pool, template_id, claims.sub, WsRole::Editor)
        .await
        .map_err(|_| actix_web::error::ErrorForbidden("droits insuffisants"))?;

    let (response, mut session, mut msg_stream) = actix_ws::handle(&req, body)?;
    let version = query.version;
    let state = state.clone();

    actix_web::rt::spawn(async move {
        // 1) Attend les paramètres de démarrage (premier message texte).
        let params: StartParams = loop {
            match msg_stream.next().await {
                Some(Ok(actix_ws::Message::Text(txt))) => {
                    break serde_json::from_str(&txt).unwrap_or_default();
                }
                Some(Ok(actix_ws::Message::Ping(p))) => {
                    let _ = session.pong(&p).await;
                }
                Some(Ok(_)) => continue,
                _ => return,
            }
        };

        // 2) Construit la requête d'exécution.
        let request = match crate::executor::build_debug_request(
            &state,
            template_id,
            version,
            params.variables,
        )
        .await
        {
            Ok(r) => r,
            Err(e) => {
                let _ = session
                    .text(json!({ "type": "error", "message": e.to_string() }).to_string())
                    .await;
                let _ = session.close(None).await;
                return;
            }
        };

        // 3) Ouvre le flux gRPC bidirectionnel et envoie DebugStart.
        let (out_tx, out_rx) = mpsc::channel::<proto::DebugCommand>(16);
        let start = proto::DebugCommand {
            execution_id: request.execution_id.clone(),
            command: Some(proto::debug_command::Command::Start(proto::DebugStart {
                request: Some(request),
                breakpoint_node_ids: params.breakpoints,
                watch_variables: params.watch,
            })),
        };
        if out_tx.send(start).await.is_err() {
            return;
        }
        let mut inbound =
            match crate::grpc::debug_pipeline(
                &state.config.engine_grpc_url,
                state.config.engine_grpc_token.as_deref(),
                out_rx,
            )
            .await
            {
                Ok(s) => s,
                Err(e) => {
                    let _ = session
                        .text(json!({ "type": "error", "message": e.to_string() }).to_string())
                        .await;
                    let _ = session.close(None).await;
                    return;
                }
            };

        // 4) Événements gRPC → navigateur (tâche dédiée).
        let mut event_session = session.clone();
        let events_task = actix_web::rt::spawn(async move {
            while let Ok(Some(event)) = inbound.message().await {
                if let Some(text) = debug_event_to_json(&event) {
                    if event_session.text(text).await.is_err() {
                        break;
                    }
                }
            }
            let _ = event_session.close(None).await;
        });

        // 5) Commandes navigateur → gRPC.
        while let Some(Ok(msg)) = msg_stream.next().await {
            match msg {
                actix_ws::Message::Text(txt) => {
                    let Ok(cmd) = serde_json::from_str::<ClientCommand>(&txt) else {
                        continue;
                    };
                    let command = match cmd.cmd.as_str() {
                        "step" => proto::debug_command::Command::Step(proto::DebugStep {}),
                        "continue" => {
                            proto::debug_command::Command::Continue(proto::DebugContinue {})
                        }
                        "stop" => proto::debug_command::Command::Stop(proto::DebugStop {}),
                        _ => continue,
                    };
                    let _ = out_tx
                        .send(proto::DebugCommand {
                            execution_id: String::new(),
                            command: Some(command),
                        })
                        .await;
                    if cmd.cmd == "stop" {
                        break;
                    }
                }
                actix_ws::Message::Ping(p) => {
                    let _ = session.pong(&p).await;
                }
                actix_ws::Message::Close(_) => break,
                _ => {}
            }
        }

        drop(out_tx); // ferme le flux → l'exécuteur du moteur s'arrête
        events_task.abort();
        let _ = session.close(None).await;
    });

    Ok(response)
}

/// Traduit un `DebugEvent` en ligne JSON pour le navigateur.
fn debug_event_to_json(event: &proto::DebugEvent) -> Option<String> {
    match &event.event {
        Some(proto::debug_event::Event::BreakpointHit(b)) => {
            Some(json!({ "type": "breakpoint", "node_id": b.node_id }).to_string())
        }
        Some(proto::debug_event::Event::DataAvailable(d)) => Some(
            json!({
                "type": "data",
                "node_id": d.node_id,
                "input": serde_json::from_str::<Value>(&d.input_json).unwrap_or_else(|_| json!({})),
                "output": serde_json::from_str::<Value>(&d.output_json).unwrap_or_else(|_| json!({})),
                "watched": d.watched_variables,
            })
            .to_string(),
        ),
        Some(proto::debug_event::Event::ExecutionEvent(ev)) => crate::executor::event_to_json(ev),
        None => None,
    }
}
