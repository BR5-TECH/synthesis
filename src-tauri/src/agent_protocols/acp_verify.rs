//! ACP verification: one `initialize` over the backend's transport
//! (PAB-FR-CNTI, PAB-FR-BIGE, PAB-FR-SDWL).

use std::time::{Duration, Instant};

use serde_json::json;

use super::*;
use crate::agentic::SecretString;
use crate::protocol_exec::acp::connect::AcpEndpoint;
use crate::protocol_exec::acp::container::StdioContainerSpec;
use crate::protocol_exec::acp::initialize::{initialize, AgentInitialize, InitializeError};
use crate::protocol_exec::acp::jsonrpc::{JsonRpcConnection, RefuseAll};
use crate::protocol_exec::acp::TransportError;

/// How long the close of a verification connection may take. A stdio close
/// removes the container.
const CLOSE_LIMIT: Duration = Duration::from_secs(10);

/// The endpoint of a checked ACP connection. A stdio verification gets a
/// container name of its own.
pub fn endpoint_of(connection: &CheckedConnection) -> AcpEndpoint {
    match connection.transport {
        Transport::AcpWebsocket => {
            AcpEndpoint::WebSocket { url: connection.url.clone().unwrap_or_default() }
        }
        Transport::AcpHttp => AcpEndpoint::Http { url: connection.url.clone().unwrap_or_default() },
        _ => AcpEndpoint::Stdio {
            spec: StdioContainerSpec {
                name: format!("synthesis-acp-verify-{}", new_backend_id()),
                image: connection.image.clone().unwrap_or_default(),
                command: connection.command.clone(),
                env_vars: connection.env_vars.clone(),
                mounts: Vec::new(),
                workdir: None,
            },
        },
    }
}

/// PAB-FR-RLOE: the typed error of a failed transport step.
fn transport_failure(error: &TransportError) -> String {
    error.code()
}

/// PAB-FR-SDWL: the stored summary of an `initialize` answer.
pub fn agent_summary(answer: &AgentInitialize) -> AcpAgentSummary {
    AcpAgentSummary {
        name: answer.name.clone(),
        title: answer.title.clone(),
        version: answer.version.clone(),
        protocol_version: u32::try_from(answer.protocol_version).unwrap_or(u32::MAX),
        load_session: answer.load_session,
        resume_session: answer.resume_session,
        close_session: answer.close_session,
        auth_methods: answer
            .auth_methods
            .iter()
            .map(|m| AuthMethod { id: m.id.clone(), name: m.name.clone() })
            .collect(),
    }
}

async fn run(
    connector: &dyn AcpConnector,
    endpoint: &AcpEndpoint,
    bearer: Option<SecretString>,
    limit: Duration,
) -> Result<AcpAgentSummary, String> {
    let deadline = Instant::now() + limit;
    let transport =
        connector.open(endpoint, bearer, limit).await.map_err(|error| transport_failure(&error))?;
    let mut connection = JsonRpcConnection::new(transport, Box::new(RefuseAll));
    // PAB-FR-CNTI: a verification declares no client capability and opens no
    // session.
    let remaining = deadline.saturating_duration_since(Instant::now());
    let answer = initialize(&mut connection, json!({}), remaining).await;
    let _ = tokio::time::timeout(CLOSE_LIMIT, connection.close()).await;
    match answer {
        Ok(answer) => Ok(agent_summary(&answer)),
        Err(InitializeError::VersionUnsupported(_)) => Err(ERR_PROTOCOL_VERSION_UNSUPPORTED.into()),
        Err(InitializeError::Transport(error)) => Err(transport_failure(&error)),
    }
}

/// PAB-FR-CNTI / PAB-FR-BIGE: open the endpoint, send `initialize`, read the
/// answer, and close, all within `limit`.
///
/// The work runs on a thread of its own with its own runtime: a command body
/// runs inside the blocking section of the Tauri runtime, where no second
/// runtime can start.
pub fn verify_acp(
    connector: &dyn AcpConnector,
    endpoint: &AcpEndpoint,
    bearer: Option<SecretString>,
    limit: Duration,
) -> Result<AcpAgentSummary, String> {
    std::thread::scope(|scope| {
        let worker = scope.spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|_| ERR_UNREACHABLE.to_string())?;
            runtime.block_on(async {
                // The close of a stdio container is outside `limit`, so a
                // timed-out verification still removes its container.
                match tokio::time::timeout(
                    limit + CLOSE_LIMIT,
                    run(connector, endpoint, bearer, limit),
                )
                .await
                {
                    Ok(result) => result,
                    Err(_) => Err(ERR_TIMED_OUT.to_string()),
                }
            })
        });
        worker.join().unwrap_or_else(|_| Err(ERR_PROTOCOL_ERROR.to_string()))
    })
}
