//! EAC-FR-NBVE / `EAA-execute-a2a-agent.md`: one turn of a remote agent
//! through the Agent2Agent protocol, version 1.0, over its JSON-RPC binding
//! with streaming.
//!
//! The remote agent cannot see the working copy, so every turn moves its code
//! through the git branch exchange (EAA-FR-OCTN). The stream, the stop, the
//! activity, and the result follow the ACP turn's shapes: the emitter and the
//! stop of `acp_turn` serve both.
//!
//! Steering (EAA-FR-EJYQ, EAA-FR-RYPM) is not delivered by this build. The
//! request's inbox is the extension point: a turn that reads it would send
//! `CancelTask` or wait for `TASK_STATE_COMPLETED` in `turn::follow`, and then
//! open a new task in the same `contextId` with `message::build`.

use std::time::Instant;

use super::*;
use crate::agent_protocols::ProtocolLaunch;
use crate::protocol_exec::a2a::A2aEndpoint;

mod message;
mod outcome;
mod turn;
mod view;

/// EAA-FR-CKRV: the transport id of every record.
pub(super) const TRANSPORT: &str = "a2a_jsonrpc";

/// EAA-FR-DHKT: the vendor of a backend's sessions.
pub(super) fn vendor_of(backend_id: &str) -> String {
    format!("a2a:{backend_id}")
}

/// EAA-FR-CKRV: whether a protocol version has the major version 1.
fn major_is_one(version: &str) -> bool {
    version.trim().split('.').next().is_some_and(|major| major.trim() == "1")
}

impl AgentCliExecutor {
    /// EAA-FR-CKRV, EAA-FR-NPGZ: the checks of an A2A turn that need no
    /// connection, then the turn.
    pub(super) async fn launch_a2a<S>(
        &self,
        sink: &S,
        context: &LaunchContext<'_>,
        request: AgentExecutionRequest,
        launch: ProtocolLaunch,
        collaborators: Arc<acp_turn::ProtocolCollaborators>,
        started: Instant,
    ) -> Result<AgentExecution, AgentExecutionError>
    where
        S: LogSink + Clone + Send + Sync + 'static,
    {
        let fail = |code: &str| {
            AgentExecutionError::ProtocolLaunchFailed(ProtocolLaunchFailure {
                code: code.to_string(),
                message: None,
            })
        };
        // EAA-FR-CKRV: the interface of the stored card.
        let Some(card) = launch.record.card.clone() else {
            return Err(fail(crate::agent_protocols::ERR_NOT_VERIFIED));
        };
        if !major_is_one(&card.interface.protocol_version) {
            return Err(fail("protocol_version_unsupported"));
        }
        // EAA-FR-NPGZ: the skill the stage binding names.
        let skill_id = launch
            .record
            .stages
            .get(request.turn_kind.selection_key())
            .and_then(|binding| binding.skill_id.clone());
        let directory = self.validate_directory(context.fs, &request.execution_directory)?;

        // EAC-FR-WLOC: a session of another vendor is not resumed here.
        let vendor = vendor_of(&launch.record.id);
        let resume = request.task.resume.clone().filter(|r| !r.is_empty());
        if let Some(resume) = &resume {
            if resume.session_id.is_none()
                || resume.vendor.as_deref().is_some_and(|held| held != vendor)
            {
                logging::log_info(
                    sink,
                    &BUFFER,
                    &[Domain::Ai, Domain::Backend],
                    "a2a resume refused before connect",
                    log_fields! {
                        "backend_id" => launch.record.id.as_str(),
                        "transport" => TRANSPORT,
                        "task_id" => "",
                        "state" => "",
                        "outcome" => "resume_unavailable",
                    },
                );
                return Ok(launch_outcome::resume_unavailable(started));
            }
        }
        if request.cancellation.is_cancelled() {
            return Ok(launch_outcome::cancelled_before_launch(started));
        }
        let plan = turn::A2aPlan {
            backend_id: launch.record.id.clone(),
            backend_name: launch.record.name.clone(),
            endpoint: A2aEndpoint {
                url: card.interface.url.clone(),
                tenant: card.interface.tenant.clone().filter(|t| !t.is_empty()),
                bearer: launch.bearer,
            },
            skill_id,
            directory,
            resume,
            started,
        };
        turn::run(sink, &collaborators, request, plan).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // EAA-FR-CKRV: a protocol version whose major version is 1.
    #[test]
    fn only_major_version_one_is_spoken() {
        assert!(major_is_one("1.0"));
        assert!(major_is_one("1"));
        assert!(major_is_one(" 1.2 "));
        assert!(!major_is_one("0.3.0"));
        assert!(!major_is_one("2.0"));
        assert_eq!(vendor_of("b1"), "a2a:b1");
    }
}
