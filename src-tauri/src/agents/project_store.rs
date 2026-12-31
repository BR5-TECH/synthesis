//! The Project agent files — `specifications/core/PSS-project-settings-storage.md`
//! PSS-FR-AGFL through PSS-FR-AGWT.
//!
//! A Project agent is one file, `<worktree>/.synthesis/agents/<id>.toml`, so a
//! create, an update, and a delete each touch exactly one file and two
//! contributors who change different agents cause no merge conflict. The files
//! are committed. A file holds persona fields only (PSS-FR-AGKY): no id (the
//! file name is the id), no timestamp, no provider, no URL, and no key.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::{validate_nickname, Agent, AgentCard};
use crate::ai_api::ReasoningChoice;
use crate::fs::{EntryKind, FsError, RootFs};

/// The folder of the Project agent files, inside `.synthesis/`.
const AGENTS_DIR: &str = "agents";
/// The extension of a Project agent file.
const EXTENSION: &str = "toml";

/// The persona fields of one Project agent file (PSS-FR-AGKY).
///
/// `#[serde(default)]` so a hand-edited file missing a key still loads. A key
/// that is not declared here is ignored on read and is gone on the next write
/// of the file, which is how a stray `provider` or `apiKey` never survives.
///
/// Field order is load-bearing for TOML: every scalar is declared before
/// `reasoning`, which serialises as a table.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
struct AgentFile {
    nickname: String,
    title: String,
    model_id: String,
    instructions: String,
    voice: String,
    /// AGR-FR-EPYX.
    #[serde(skip_serializing_if = "Option::is_none")]
    voice_speed_percent: Option<u16>,
    #[serde(skip_serializing_if = "String::is_empty")]
    voice_style: String,
    /// PSS-FR-AGKY / AGR-FR-IGIL: the selected project skill paths. A file
    /// without the key reads as an empty selection (AGR-FR-XWVP), and an empty
    /// selection writes no key, so a file of an agent that selects nothing
    /// stays as it was.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    skills: Vec<String>,
    /// PSS-FR-AGKY / AGR-FR-HMVQ: the synthesis skill paths the agent turns
    /// off, under the key `disabledSkills`. A file without the key reads as an
    /// empty list (AGR-FR-WDZT), and an empty list writes no key.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    disabled_skills: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reasoning: Option<ReasoningChoice>,
    /// AGR-FR-SFLA: the card is shared with the project as the agent is. A
    /// table, so it stays after every scalar.
    #[serde(skip_serializing_if = "AgentCard::is_unset")]
    card: AgentCard,
}

/// What reading the folder found: the agents that loaded, and the names of the
/// files that were skipped (PSS-FR-AGRD).
#[derive(Debug, Default)]
pub struct ProjectAgentFiles {
    pub agents: Vec<Agent>,
    pub skipped: Vec<String>,
}

/// `<synthesis root>/.synthesis/agents` (SBS-FR-NDTZ).
fn agents_dir(root: &RootFs) -> PathBuf {
    root.synthesis_root().path().join(".synthesis").join(AGENTS_DIR)
}

fn agent_path(root: &RootFs, id: &str) -> PathBuf {
    agents_dir(root).join(format!("{id}.{EXTENSION}"))
}

/// An id is a bare filename-safe token. It is checked before it is joined into
/// a path, so an id received from the frontend cannot name a file elsewhere.
pub fn is_valid_id(id: &str) -> bool {
    crate::notes::is_valid_id(id)
}

fn agent_of(id: &str, file: AgentFile) -> Agent {
    let card = super::card::effective(file.card, &file.nickname, &file.title);
    Agent {
        card,
        id: id.to_string(),
        identity: None,
        remote: None,
        nickname: file.nickname,
        title: file.title,
        model_id: file.model_id,
        instructions: file.instructions,
        voice: file.voice,
        voice_speed_percent: file.voice_speed_percent,
        voice_style: file.voice_style,
        skills: file.skills,
        disabled_skills: file.disabled_skills,
        // A Project agent carries no timestamp (PSS-FR-AGKY).
        created_at: String::new(),
        updated_at: String::new(),
        reasoning: file.reasoning,
    }
}

/// PSS-FR-AGRD: every Project agent of the worktree, in the order of the file
/// names. An absent folder is an empty list. A file that cannot be parsed,
/// whose name is not a valid id, or whose nickname fails the nickname rule is
/// skipped and reported in `skipped`; it never stops the others from loading.
pub fn list(root: &RootFs) -> Result<ProjectAgentFiles, String> {
    let dir = agents_dir(root);
    let entries = match root.list_dir(&dir) {
        Ok(entries) => entries,
        Err(FsError::NotFound { .. }) | Err(FsError::NotADirectory { .. }) => {
            return Ok(ProjectAgentFiles::default())
        }
        Err(e) => return Err(format!("failed to list the project agents: {e}")),
    };
    let mut out = ProjectAgentFiles::default();
    for entry in entries {
        let Some(id) = entry.name.strip_suffix(&format!(".{EXTENSION}")).map(str::to_string) else {
            continue;
        };
        if entry.kind != EntryKind::File {
            continue;
        }
        if !is_valid_id(&id) {
            out.skipped.push(entry.name);
            continue;
        }
        match root.read_toml::<AgentFile>(agent_path(root, &id)) {
            Ok(file) if validate_nickname(&file.nickname).is_ok() => {
                out.agents.push(agent_of(&id, file));
            }
            _ => out.skipped.push(entry.name),
        }
    }
    Ok(out)
}

/// PSS-FR-AGFL: write the one file of one agent.
pub fn write(root: &RootFs, agent: &Agent) -> Result<(), String> {
    if !is_valid_id(&agent.id) {
        return Err(super::ERR_AGENT_NOT_FOUND.into());
    }
    let file = AgentFile {
        nickname: agent.nickname.clone(),
        title: agent.title.clone(),
        model_id: agent.model_id.clone(),
        instructions: agent.instructions.clone(),
        voice: agent.voice.clone(),
        voice_speed_percent: agent.voice_speed_percent,
        voice_style: agent.voice_style.clone(),
        skills: agent.skills.clone(),
        disabled_skills: agent.disabled_skills.clone(),
        reasoning: agent.reasoning.clone(),
        card: agent.card.clone(),
    };
    root.write_toml_atomic(agent_path(root, &agent.id), &file)
        .map_err(|e| format!("failed to write the project agent: {e}"))
}

/// Whether the worktree holds a file for this id.
pub fn exists(root: &RootFs, id: &str) -> bool {
    is_valid_id(id) && root.file_info(agent_path(root, id)).is_ok()
}

/// PSS-FR-AGFL: remove the one file of one agent. Idempotent: a file that is
/// already gone is not an error.
pub fn remove(root: &RootFs, id: &str) -> Result<(), String> {
    if !is_valid_id(id) {
        return Ok(());
    }
    match root.delete_under(agents_dir(root), format!("{id}.{EXTENSION}"), false) {
        Ok(()) | Err(FsError::NotFound { .. }) => Ok(()),
        Err(e) => Err(format!("failed to delete the project agent: {e}")),
    }
}
