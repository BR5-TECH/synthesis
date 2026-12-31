//! A new remote task and its message, as the record holds them before any send
//! (RDG-FR-IYBD).

use super::files::Outbound;
use crate::agent_conversations::ConversationOrigin;
use crate::delegation::record::{DelegatedTask, DelegatedTaskState};
use crate::delegation::remote::{MessageApproval, Protocol, RemoteMessage, RemoteTask};
use crate::remote_agents::operations::Offered;
use crate::remote_agents::{origin_of, Approval};

/// A message that waits for the author where the agent asks first
/// (RDG-FR-BIVT).
pub fn message(brief: String, files: &[Outbound], approval: Approval) -> RemoteMessage {
    RemoteMessage {
        brief,
        files: files.iter().map(Outbound::record).collect(),
        approval: match approval {
            Approval::Ask => MessageApproval::Waiting,
            Approval::Auto => MessageApproval::NotNeeded,
        },
        sent_at: None,
    }
}

/// The task `id` for `agent`, or `None` for an agent with no interface.
pub fn task(
    agent: &Offered,
    id: String,
    title: String,
    brief: String,
    files: &[Outbound],
    origin: &ConversationOrigin,
) -> Option<DelegatedTask> {
    let interface = agent.agent.interface.as_ref()?;
    let mut task = DelegatedTask::queued(id, agent.agent.name.clone(), title);
    if agent.approval == Approval::Ask {
        task.state = DelegatedTaskState::AwaitingApproval;
    }
    task.remote = Some(RemoteTask {
        address_id: agent.address_id.clone(),
        agent_key: agent.agent.key.clone(),
        agent_name: agent.agent.name.clone(),
        destination: origin_of(&interface.url).unwrap_or_default(),
        messages: vec![message(brief, files, agent.approval)],
        background: false,
        question: None,
        cause: None,
        detail: None,
        files: Vec::new(),
        not_kept: Default::default(),
        reported: false,
        protocol: Some(Protocol {
            interface_url: interface.url.clone(),
            binding: interface.binding,
            tenant: interface.tenant.clone(),
            streaming: agent.agent.streaming,
            skill_id: agent.agent.skill_id.clone(),
            input_modes: agent.agent.input_modes.clone(),
            remote_task_id: None,
            context_id: None,
            file_urls: Default::default(),
            origin: origin.clone(),
            report_comment_id: None,
        }),
    });
    Some(task)
}
