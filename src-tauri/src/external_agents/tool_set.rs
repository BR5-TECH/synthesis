//! The tools of a connection grant (EXA-FR-TXIH to EXA-FR-UBSE).

use rig::completion::ToolDefinition;
use rig::tool::{DynamicTool, ToolErrorKind, ToolExecutionError};
use serde_json::{json, Value};
use tauri::{AppHandle, Runtime};

use crate::agent_conversations::{
    external_tools, external_tools_ungated, ConversationOrigin, OwnedRoots,
};
use crate::comments::{self, DiscussionTarget, FactorySurface, Participant};
use crate::fs::RootFs;
use crate::logging::LogSink;
use crate::tools as t;
use crate::tools::external_discussions as xdt;

/// EXA contract surface: the read tools.
pub const READ: [&str; 29] = [
    t::spec_search::NAME,
    t::file_read::NAME,
    t::draft_search::NAME,
    t::draft_read::NAME,
    t::note_search::NAME,
    t::document_search::NAME,
    t::document_get::NAME,
    t::measure_document::NAME,
    t::skill_list::NAME,
    t::skill_search::NAME,
    t::skill_load::NAME,
    t::factory_tools::READ_HLD_FEATURE,
    t::factory_tools::LIST_HLD_FEATURES,
    t::factory_tools::LIST_SPECIFICATIONS,
    t::factory_tools::READ_FACTORY_BRIEF,
    t::factory_tools::READ_FACTORY_STATE,
    t::factory_tools::READ_FACTORY_INBOX,
    t::factory_tools::READ_FACTORY_SPEND,
    t::factory_tools::READ_RUN_FACTS,
    t::factory_tools::READ_RUN_ACTIVITY,
    t::factory_tools::READ_TASK_COVERAGE,
    t::plan_issue_read::LIST_NAME,
    t::plan_issue_read::SEARCH_NAME,
    t::plan_issue_read::READ_NAME,
    t::plan_issue_read::milestones::NAME,
    t::openspec_list_specs::NAME,
    t::openspec_read_spec::NAME,
    t::openspec_list_changes::NAME,
    t::memory_tools::RECALL,
];

/// EXA contract surface: the actions of the Maintainer, on the terms of
/// `MNT-maintainer.md`, and the new document (`CDT-create-document-tool.md`).
/// They work on no discussion.
pub const ACT: [&str; 4] = [
    t::factory_tools::MESSAGE_RUN,
    t::factory_tools::RESTART_RUN_TURN,
    t::factory_tools::HOLD_ITEM,
    t::create_document::NAME,
];

/// EXA contract surface: the tools that ask, propose, decide, pause, and
/// report. Each one takes a `discussion_id` (EXA-FR-IFAM).
pub const IN_DISCUSSION: [&str; 21] = [
    t::ask_user_comment::NAME,
    t::ask_discussion_questions::NAME,
    t::show_surface::NAME,
    t::request_document_export::NAME,
    t::propose_draft_changes::NAME,
    t::propose_prompt_changes::NAME,
    t::propose_diagram_changes::NAME,
    t::propose_new_draft::NAME,
    t::propose_plan_changes::NAME,
    t::propose_change_edits::NAME,
    t::propose_new_change::NAME,
    t::request_change_action::NAME,
    t::decide_draft_changes::NAME,
    t::decide_prompt_changes::NAME,
    t::decide_change_edits::NAME,
    t::factory_tools::PROPOSE_QUEUE_CHANGE,
    t::factory_tools::PROPOSE_RUN_START,
    t::factory_tools::PROPOSE_FOCUS,
    t::factory_tools::SHOW_DECISIONS,
    t::factory_tools::PAUSE_FACTORY_RUNS,
    t::factory_tools::REPORT_TASK_COVERAGE,
];

/// The argument that names the discussion.
const DISCUSSION_ID: &str = "discussion_id";

/// Who calls, and in which open project.
pub struct Caller<'a, R: Runtime> {
    pub app: &'a AppHandle<R>,
    pub roots: OwnedRoots,
    pub author: Participant,
    /// EXA-FR-VEGB: the file session of this call.
    pub session: &'a str,
}

/// An origin for a tool that works on no discussion.
fn origin_of(target: DiscussionTarget) -> ConversationOrigin {
    ConversationOrigin { discussion_id: String::new(), target, fragment_target: None }
}

fn floor() -> DiscussionTarget {
    DiscussionTarget::Factory { surface: FactorySurface::Floor, subject: None }
}

fn change_target() -> DiscussionTarget {
    DiscussionTarget::Change { stream_id: String::new(), change: String::new() }
}

fn named(tools: Vec<DynamicTool>, name: &str) -> Option<DynamicTool> {
    tools.into_iter().find(|tool| tool.name().as_str() == name)
}

fn refusal(kind: ToolErrorKind, retryable: bool, message: impl Into<String>) -> ToolExecutionError {
    ToolExecutionError::new(kind, message).with_retryable(retryable)
}

/// EXA-FR-IFAM.
fn unknown_discussion() -> ToolExecutionError {
    refusal(
        ToolErrorKind::NotFound,
        true,
        "No open discussion has this `discussion_id`. List the discussions, or open one with `open_discussion`.",
    )
}

/// EXA-FR-UBSE.
fn not_available(name: &str) -> ToolExecutionError {
    if name == t::memory_tools::RECALL {
        let off = "The memory of the application is off. Continue without it.";
        return refusal(ToolErrorKind::PermissionDenied, false, off);
    }
    let message = match t::openspec_list_specs::NAME == name
        || t::openspec_read_spec::NAME == name
        || t::openspec_list_changes::NAME == name
    {
        true => "This project does not use OpenSpec now, or its CLI is not available.",
        false => "The plan of this project is not available now: its delivery source is not set, or it is not valid.",
    };
    refusal(ToolErrorKind::PermissionDenied, false, message)
}

/// EXA-FR-HCVY: the targets that a propose tool takes, for the refusal.
fn targets_of(name: &str) -> &'static str {
    match name {
        t::propose_draft_changes::NAME
        | t::propose_new_draft::NAME
        | t::decide_draft_changes::NAME => "a change",
        t::decide_prompt_changes::NAME => "a file",
        t::show_surface::NAME | t::request_document_export::NAME => {
            "a change, a file, an OpenSpec change, or the map"
        }
        t::propose_prompt_changes::NAME => "a file, or a Factory surface",
        t::propose_diagram_changes::NAME => "a change, a file, or a Factory surface",
        t::propose_change_edits::NAME
        | t::decide_change_edits::NAME
        | t::propose_new_change::NAME
        | t::request_change_action::NAME => "an OpenSpec change",
        t::factory_tools::PROPOSE_QUEUE_CHANGE | t::factory_tools::REPORT_TASK_COVERAGE => {
            "a Factory surface"
        }
        t::factory_tools::PROPOSE_RUN_START
        | t::factory_tools::PROPOSE_FOCUS
        | t::factory_tools::PAUSE_FACTORY_RUNS => {
            "the Factory surface `floor`, `batch`, `run`, `failure`, or `merge`"
        }
        // FTL-FR-CWDG.
        t::factory_tools::SHOW_DECISIONS => "the Factory surface `floor`",
        _ => "any target",
    }
}

impl<R: Runtime> Caller<'_, R>
where
    AppHandle<R>: LogSink + Clone + Send + Sync + 'static,
{
    fn set_of(&self, origin: &ConversationOrigin) -> Vec<DynamicTool> {
        external_tools(self.app, self.session, self.roots.borrowed(), origin, &self.author)
    }

    /// The tool for one call, and the arguments that it gets. `None` for a name
    /// that is not in the external set.
    pub fn tool(
        &self,
        name: &str,
        mut arguments: Value,
    ) -> Option<Result<(DynamicTool, Value), ToolExecutionError>> {
        if let Some(tool) = named(xdt::tools(self.app, &self.roots, &self.author), name) {
            return Some(Ok((tool, arguments)));
        }
        if READ.contains(&name) || ACT.contains(&name) {
            // Such a tool uses nothing of its origin. The Factory reads are in
            // the set of a Factory surface alone, and the OpenSpec reads in the
            // set of each other target.
            let found = [DiscussionTarget::Map, floor()]
                .into_iter()
                .find_map(|target| named(self.set_of(&origin_of(target)), name));
            return Some(found.map(|tool| (tool, arguments)).ok_or_else(|| not_available(name)));
        }
        if !IN_DISCUSSION.contains(&name) {
            return None;
        }
        let id = arguments
            .as_object_mut()
            .and_then(|fields| fields.shift_remove(DISCUSSION_ID))
            .and_then(|id| id.as_str().map(str::to_string))
            .unwrap_or_default();
        Some(self.in_discussion(name, &id).map(|tool| (tool, arguments)))
    }

    /// EXA-FR-IFAM, EXA-FR-HCVY: the propose tool of a turn on the discussion.
    fn in_discussion(&self, name: &str, id: &str) -> Result<DynamicTool, ToolExecutionError> {
        let discussion =
            comments::read_discussion_by_id(&self.roots.store, &self.roots.worktree, id)
                .filter(|discussion| !discussion.resolved)
                .ok_or_else(unknown_discussion)?;
        let wrong = || {
            let targets = targets_of(name);
            refusal(
                ToolErrorKind::InvalidArgs,
                true,
                format!("This tool works in a discussion about {targets}. Open one with `open_discussion`."),
            )
        };
        // PND-FR-YFES: this tool is attached to nearly each target and refuses
        // all but one of them.
        if name == t::propose_new_draft::NAME
            && !matches!(discussion.target, DiscussionTarget::Draft { .. })
        {
            return Err(wrong());
        }
        named(self.set_of(&ConversationOrigin::of(&discussion)), name).ok_or_else(|| {
            match name == t::propose_plan_changes::NAME {
                true => not_available(name),
                false => wrong(),
            }
        })
    }
}

/// EXA-FR-TXIH: the definition of each tool of the set, in the order of the
/// contract surface. It needs no open project: a definition is fixed text, and
/// `anywhere` only fills the constructors.
pub fn definitions<R: Runtime>(app: &AppHandle<R>, anywhere: &RootFs) -> Vec<ToolDefinition>
where
    AppHandle<R>: LogSink + Clone + Send + Sync + 'static,
{
    let roots = OwnedRoots::new(anywhere.clone(), anywhere.clone());
    let caller = Caller { app, roots, author: super::participant("", ""), session: "" };
    let draft = DiscussionTarget::Draft { draft_id: String::new() };
    let artifact = DiscussionTarget::Artifact { artifact_id: String::new() };
    let mut known: Vec<ToolDefinition> = Vec::new();
    for target in [draft, artifact, change_target(), floor()] {
        known.extend(caller.set_of(&origin_of(target)).iter().map(DynamicTool::definition));
    }
    let map = origin_of(DiscussionTarget::Map);
    let gated = external_tools_ungated(app, caller.roots.borrowed(), &map, &caller.author);
    known.extend(gated.iter().map(DynamicTool::definition));
    let own = xdt::tools(app, &caller.roots, &caller.author);
    let mut wanted = Vec::new();
    let find = |name: &str| known.iter().find(|d| d.name.as_str() == name).cloned();
    wanted.extend(READ.iter().filter_map(|name| find(name)));
    wanted.extend(own.iter().map(DynamicTool::definition));
    wanted.extend(ACT.iter().filter_map(|name| find(name)));
    wanted.extend(IN_DISCUSSION.iter().filter_map(|name| find(name)).map(with_discussion));
    wanted
}

/// EXA-FR-IFAM: the definition with the `discussion_id` argument, first.
fn with_discussion(mut definition: ToolDefinition) -> ToolDefinition {
    let Some(schema) = definition.parameters.as_object_mut() else { return definition };
    let mut properties = serde_json::Map::new();
    properties.insert(
        DISCUSSION_ID.into(),
        json!({
            "type": "string",
            "description": format!(
                "The discussion that the proposal goes to, from `list_discussions` or `open_discussion`. It is about {}.",
                targets_of(definition.name.as_str())
            ),
        }),
    );
    if let Some(Value::Object(own)) = schema.remove("properties") {
        properties.extend(own);
    }
    schema.insert("properties".into(), Value::Object(properties));
    let mut required = vec![Value::from(DISCUSSION_ID)];
    if let Some(Value::Array(own)) = schema.remove("required") {
        required.extend(own);
    }
    schema.insert("required".into(), Value::Array(required));
    definition
}

/// Whether a name is in the external set.
pub fn serves(name: &str) -> bool {
    READ.contains(&name)
        || ACT.contains(&name)
        || IN_DISCUSSION.contains(&name)
        || xdt::NAMES.contains(&name)
}
