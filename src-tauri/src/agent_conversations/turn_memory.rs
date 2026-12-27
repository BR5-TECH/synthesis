//! The memory in a turn: the two sections of its input (AGC-FR-WULS,
//! AGC-FR-ZSLS), the tools (MRT-FR-YTMG), the episode of its answer
//! (AGC-FR-VSKB), and the review of a resolved discussion (MEM-FR-EJJB).

use super::*;
use crate::agent_memory::core::{Question, RecentOf, TurnMemory, Writer};
use crate::agent_memory::model::{
    AgentIdentity, ChangeKind, Episode, MemoryEvent, NeedsCheck, Recalled, SourceState,
};
use crate::agent_memory::{default_identity, memory_identity, memory_of, AgentMemory};
use crate::tools::memory_tools::{self, day, Binding};

pub const TAG_MEMORY: &str = "memory";
pub const TAG_RECENT_WORK: &str = "recent_work";
pub const TAG_TOPICS: &str = "topics";

/// AGC-FR-24: `@<nickname> is thinking about <draft name>…` for a draft,
/// `@<nickname> is thinking about <artifact path>…` for an artifact, and
/// `@<nickname> is thinking…` for a note.
///
/// A draft whose record cannot be read is named by its id, so the label always
/// names a subject for a draft. The artifact path is the artifact id, which is
/// the project-relative path (AGC-FR-07).
pub(super) fn progress_label_of(
    roots: Roots<'_>,
    origin: &ConversationOrigin,
    nickname: &str,
) -> String {
    match subject_of(roots, origin) {
        Some(subject) => format!("@{nickname} is thinking about {subject}…"),
        None => format!("@{nickname} is thinking…"),
    }
}

/// The name of what a discussion is about, where it has one of its own.
fn subject_of(roots: Roots<'_>, origin: &ConversationOrigin) -> Option<String> {
    match &origin.target {
        DiscussionTarget::Draft { draft_id } => Some(
            crate::drafts::read_draft_record(roots.synthesis, draft_id)
                .map(|record| record.name)
                .unwrap_or_else(|_| draft_id.clone()),
        ),
        DiscussionTarget::Artifact { artifact_id } => Some(artifact_id.clone()),
        DiscussionTarget::Note { .. } | DiscussionTarget::Map | DiscussionTarget::Project => None,
        DiscussionTarget::Change { change, .. } => Some(change.clone()),
        DiscussionTarget::Document { .. } | DiscussionTarget::Factory { .. } => None,
    }
}

/// The subject of an episode: the kind of the discussion, and its name.
fn subject_text(roots: Roots<'_>, origin: &ConversationOrigin) -> String {
    let kind = match &origin.target {
        DiscussionTarget::Draft { .. } => "change",
        DiscussionTarget::Artifact { .. } => "file",
        DiscussionTarget::Change { .. } => "OpenSpec change",
        DiscussionTarget::Document { .. } => "reference document",
        DiscussionTarget::Note { .. } => "note",
        DiscussionTarget::Map => "the Map",
        DiscussionTarget::Project => "the project",
        DiscussionTarget::Factory { surface, subject } => {
            return match subject {
                Some(subject) => format!("Factory {} {subject}", surface.as_str()),
                None => format!("Factory {}", surface.as_str()),
            };
        }
    };
    match subject_of(roots, origin) {
        Some(name) => format!("{kind} {name}"),
        None => kind.to_string(),
    }
}

/// AGC-FR-ZSLS: one entry as the agent reads it.
fn entry_line(recalled: &Recalled) -> String {
    let entry = &recalled.entry;
    let mut line = format!(
        "- [{}] {}, confirmed {} - {}: {}",
        entry.id,
        entry.kind.as_str(),
        day(&entry.confirmed_at),
        entry.title,
        entry.body,
    );
    for NeedsCheck { source, state } in &recalled.needs_check {
        let state = match state {
            SourceState::Changed => "changed",
            SourceState::Gone => "is gone",
        };
        let (kind, name) = (source.kind.as_str(), &source.reference);
        line.push_str(&format!("\n  needs_check: the {kind} {name} {state}"));
    }
    line
}

fn memory_text(memory: &TurnMemory) -> String {
    let part = |title: &str, entries: &[Recalled], left_out: usize| {
        let mut lines: Vec<String> = entries.iter().map(entry_line).collect();
        if left_out > 0 {
            lines.push(format!("- and {left_out} more that do not fit: `recall` finds them."));
        }
        (!lines.is_empty()).then(|| format!("{title}\n{}", lines.join("\n")))
    };
    let author = part("About the author:", &memory.author, memory.left_out);
    let project = part("About this project:", &memory.project, 0);
    [author, project].into_iter().flatten().collect::<Vec<_>>().join("\n\n")
}

fn recent_text(episodes: &[Episode]) -> String {
    let line = |e: &Episode| {
        format!(
            "- {} - {} (discussion {})\n  Asked: {}\n  {} answered: {}",
            e.at, e.subject, e.discussion_id, e.request, e.agent, e.answer
        )
    };
    episodes.iter().map(line).collect::<Vec<_>>().join("\n")
}

/// MEM-FR-BMYZ, MEM-FR-HYEC: the recent work for a turn on `origin`.
fn recent_work(
    memory: &AgentMemory,
    roots: Roots<'_>,
    origin: &ConversationOrigin,
    history_from: Option<&str>,
) -> Result<Vec<Episode>, crate::agent_memory::model::MemoryError> {
    let floor = comments::FactorySurface::Floor;
    let main = match origin.target.is_floor() {
        true => Some(origin.discussion_id().to_string()),
        false => comments::find_open_factory_discussion(roots.store, floor, None).map(|d| d.id),
    };
    memory.recent_work(RecentOf {
        discussion_id: origin.discussion_id(),
        main_id: main.as_deref(),
        history_from,
    })
}

/// How many comments the history section says that it left out (AGC-FR-XOZQ).
fn omitted_comments(input: &[InputSection]) -> usize {
    let history = input.iter().find(|s| s.tag == TAG_DISCUSSION_HISTORY);
    let parts = history.map_or(&[][..], |s| s.parts.as_slice());
    let count = |part: &InputPart| match part {
        InputPart::Text(text) => omitted_count(text),
        InputPart::Image(_) => None,
    };
    parts.iter().find_map(count).unwrap_or(0)
}

/// MEM-FR-HYEC: the instant of the oldest comment that the history of the
/// Dashboard conversation holds, where it dropped some.
fn oldest_kept(
    roots: Roots<'_>,
    origin: &ConversationOrigin,
    input: &[InputSection],
) -> Option<String> {
    let omitted = omitted_comments(input);
    if omitted == 0 || !origin.target.is_floor() {
        return None;
    }
    let discussion = resolve_origin(roots, origin)?;
    discussion.comments.get(omitted).map(|c| c.created_at.clone())
}

/// MEM-FR-HYEC: the replay of a turn can start the history later than the builder
/// did (ERP-FR-IICX). `start` is its first comment, and the recent work of the
/// Dashboard conversation then reaches up to it.
pub(super) fn follow_history_start<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    roots: Roots<'_>,
    origin: &ConversationOrigin,
    agent: &Agent,
    start: usize,
    input: &mut Vec<InputSection>,
) {
    if start == 0 || !origin.target.is_floor() || !crate::agent_memory::is_on(app) {
        return;
    }
    let Some(from) = resolve_origin(roots, origin)
        .and_then(|d| d.comments.get(start).map(|c| c.created_at.clone()))
    else {
        return;
    };
    let Some(owner) = memory_identity(app, &agent.id) else { return };
    let memory = memory_of(app, &owner, Some(&roots.owned()));
    // A read that fails leaves the section of the first read.
    let Ok(recent) = recent_work(&memory, roots, origin, Some(&from)) else { return };
    let body = recent_text(&recent);
    let held = input.iter().any(|s| s.tag == TAG_RECENT_WORK);
    if held || !body.is_empty() {
        place_live(input, section(TAG_RECENT_WORK, Vec::new(), body));
    }
}

/// AGC-FR-GSZL: put the `topics` section of a turn of the default agent in the live
/// part.
pub(super) fn add_topics_section(
    roots: Roots<'_>,
    origin: &ConversationOrigin,
    agent: &Agent,
    input: &mut Vec<InputSection>,
) {
    if agent.id != agents::DEFAULT_AGENT_ID {
        return;
    }
    let Some(discussion) = resolve_origin(roots, origin) else { return };
    let body = crate::conversation::turn_topics::topics_for_turn(roots, &discussion);
    if !body.is_empty() {
        place_live(input, section(TAG_TOPICS, Vec::new(), body));
    }
}

/// MEM-FR-HFNG: how many comments of the author before this one a question holds.
const COMMENTS_BEFORE: usize = 2;

/// MEM-FR-HFNG: the title and the wait of the current topic, and the last comments of
/// the author before the trigger. A turn with no trigger comes after each comment.
fn words_before(
    roots: Roots<'_>,
    origin: &ConversationOrigin,
    trigger: Option<&str>,
) -> (String, Vec<String>) {
    let Some(discussion) = resolve_origin(roots, origin) else { return Default::default() };
    let end = trigger
        .and_then(|id| discussion.comments.iter().position(|c| c.id == id))
        .unwrap_or(discussion.comments.len());
    let earlier = &discussion.comments[..end];
    let before = earlier
        .iter()
        .rev()
        .filter(|c| matches!(c.author, Participant::Human { .. }))
        .take(COMMENTS_BEFORE)
        .map(|c| c.body.clone())
        .collect();
    let topic = earlier.iter().rev().find_map(|c| c.topic_id.as_deref());
    let topic = topic.and_then(|id| {
        crate::conversation::topics::read(roots.store).into_iter().find(|t| t.id == id)
    });
    let words = topic.map(|t| format!("{} {}", t.title, t.waits_for.unwrap_or_default()));
    (words.unwrap_or_default(), before)
}

/// AGC-FR-WULS: put the two sections in the live part. A memory that can not be
/// read gives none, and the turn goes on (MEM-FR-YULJ).
pub(super) fn add_memory_sections<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    roots: Roots<'_>,
    origin: &ConversationOrigin,
    agent: &Agent,
    trigger: Option<&str>,
    input: &mut Vec<InputSection>,
) {
    use tauri::Manager;
    let Some(at) = input.iter().position(|s| s.tag == TAG_CURRENT_COMMENT) else { return };
    // MEM-FR-YXGU.
    let store = app.state::<GlobalSettingsStore>();
    if !crate::agent_memory::is_on(app) || !agents::default_agent::has_memory(&store, &agent.id) {
        return;
    }
    let owner = match default_identity(app) {
        Ok(owner) => owner,
        Err(reason) => return unreadable(app, origin, "memory_unavailable", &reason),
    };
    let memory = memory_of(app, &owner, Some(&roots.owned()));
    let (topic, before) = words_before(roots, origin, trigger);
    // The name of the Dashboard is no subject of a talk there.
    let subject = match origin.target.is_floor() {
        true => String::new(),
        false => subject_text(roots, origin),
    };
    let comment = without_writer(&input[at].body);
    let (known, error) = memory.recall_for_turn(Question {
        comment: &comment,
        subject: &subject,
        topic: &topic,
        before: &before,
    });
    let history_from = oldest_kept(roots, origin, input);
    let recent = recent_work(&memory, roots, origin, history_from.as_deref());
    let buffer = app.project_store::<TurnRegistry>().buffer();
    if let Some(error) = error.as_ref().or(recent.as_ref().err()) {
        unreadable(app, origin, error.code(), error.reason());
    }
    let recent = recent.unwrap_or_default();
    logging::log_debug(
        app,
        buffer,
        &[Domain::Ai],
        "agent memory recalled for a turn",
        log_fields! {
            "discussionId" => origin.discussion_id(),
            "author" => known.author.len(), "project" => known.project.len(),
            "episodes" => recent.len(),
        },
    );
    for (tag, body) in [(TAG_RECENT_WORK, recent_text(&recent)), (TAG_MEMORY, memory_text(&known))]
    {
        if !body.is_empty() {
            place_live(input, section(tag, Vec::new(), body));
        }
    }
}

/// MEM-FR-YULJ.
fn unreadable<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    origin: &ConversationOrigin,
    code: &str,
    reason: &str,
) {
    logging::log_warn(
        app,
        app.project_store::<TurnRegistry>().buffer(),
        &[Domain::Ai],
        "agent memory could not be read for a turn",
        log_fields! {
            "discussionId" => origin.discussion_id(), "code" => code, "reason" => reason,
        },
    );
}

/// MRT-FR-YTMG: the two tools that read. `recall` is absent for an agent with no
/// memory, an external agent included (MEM-FR-EZGH), and while memory is off.
pub(super) fn reading_tools<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    roots: Roots<'_>,
    author: &Participant,
) -> Vec<rig::tool::DynamicTool> {
    let mut tools = Vec::new();
    let owner = match author {
        Participant::Agent { agent_id, .. } => memory_identity(app, agent_id),
        _ => None,
    };
    if let Some(owner) = owner.filter(|_| crate::agent_memory::is_on(app)) {
        tools.push(recall_tool(app, roots, owner));
    }
    tools.push(crate::tools::external_discussions::read_tool(app, &roots.owned(), author));
    tools
}

fn recall_tool<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    roots: Roots<'_>,
    owner: AgentIdentity,
) -> rig::tool::DynamicTool {
    let writer = Writer::turn(None, None, false);
    let (app, roots) = (app.clone(), roots.owned());
    let binding = Binding {
        app,
        roots,
        owner,
        writer,
        may_write: Box::new(|| false),
        author_words: Box::new(Vec::new),
    };
    memory_tools::tools(binding, &[memory_tools::RECALL]).remove(0)
}

/// MRT-FR-YTMG: whether this turn has the tools that change memory. It never depends
/// on what started the turn, so each turn of the agent presents one tool list.
fn has_writing_tools<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    agent: &Agent,
    role: Option<GroupRole>,
) -> bool {
    use tauri::Manager;
    let store = app.state::<GlobalSettingsStore>();
    agents::default_agent::has_memory(&store, &agent.id)
        && !matches!(role, Some(GroupRole::Advisor | GroupRole::Participant))
}

/// Attach the tools that change memory, before the MCP tools, which stand last
/// (CVL-FR-TJZI).
pub(super) fn insert_writing_tools<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    roots: Roots<'_>,
    origin: &ConversationOrigin,
    agent: &Agent,
    role: Option<GroupRole>,
    turn: &AgentTurn,
    tools: &mut Vec<rig::tool::DynamicTool>,
) {
    let trigger = turn.trigger_comment_id.clone();
    if !crate::agent_memory::is_on(app) || !has_writing_tools(app, agent, role) {
        return;
    }
    let Some(owner) = memory_identity(app, &agent.id) else { return };
    let writer =
        Writer::turn(Some(turn.id.clone()), Some(origin.discussion_id().to_string()), false);
    // MRT-FR-CWBM: the comment that started the turn, and each later one of the
    // author, which the turn gets as steering. The turn of a speech reads the
    // comment that the speech became.
    let (owned, of) = (roots.owned(), origin.clone());
    let started = turn.started_at.clone();
    // MEM-FR-GNEB: a speech is the author's own, also before its comment exists.
    let by_speech = trigger.is_none();
    let author_words = Arc::new(move || {
        let Some(discussion) = resolve_origin(owned.borrowed(), &of) else { return Vec::new() };
        let from = discussion
            .comments
            .iter()
            .position(|c| Some(&c.id) == trigger.as_ref() || c.created_at >= started)
            .unwrap_or(discussion.comments.len());
        let own = discussion.comments.into_iter().skip(from);
        own.filter(|c| matches!(c.author, Participant::Human { .. }))
            .map(|c| c.body)
            .collect::<Vec<String>>()
    });
    let said = Arc::clone(&author_words);
    let may_write = Box::new(move || by_speech || !said().is_empty());
    let binding = Binding {
        app: app.clone(),
        roots: roots.owned(),
        owner,
        writer,
        may_write,
        author_words: Box::new(move || author_words()),
    };
    let at = tools
        .iter()
        .position(|tool| tool.name().as_str().starts_with(crate::mcp::tool::NAME_PREFIX))
        .unwrap_or(tools.len());
    tools.splice(at..at, memory_tools::tools(binding, &memory_tools::WRITING));
}

/// The text of `current_comment` without the name of its writer, which stands
/// before it.
fn without_writer(body: &str) -> String {
    let text = body.strip_prefix('@').and_then(|rest| rest.split_once(':'));
    match text {
        Some((writer, text)) if !writer.contains(char::is_whitespace) => {
            text.trim_start().to_string()
        }
        _ => body.to_string(),
    }
}

/// AGC-FR-VSKB: keep what the turn answered, where it posted a comment.
pub(super) fn note_episode<R: tauri::Runtime, E>(
    app: &tauri::AppHandle<R>,
    plan: &TurnPlan,
    outcome: &Result<Result<comments::Discussion, TurnEnd>, E>,
) {
    let posted = matches!(outcome, Ok(Ok(_) | Err(TurnEnd::Asked | TurnEnd::Proposed)));
    let advises = matches!(role_of(plan), Some(GroupRole::Advisor));
    let notes = posted && !advises && plan.sub_agent.is_none();
    if !notes || !crate::agent_memory::is_on(app) {
        return;
    }
    let Some(owner) = memory_identity(app, &plan.agent.id) else { return };
    let memory = memory_of(app, &owner, Some(&plan.roots));
    let roots = plan.roots.borrowed();
    let Some(discussion) = resolve_origin(roots, &plan.origin) else { return };
    let mine = |c: &&comments::Comment| matches!(&c.author, Participant::Agent { agent_id, .. } if *agent_id == plan.agent.id);
    let Some(answer) = discussion.comments.iter().rev().find(mine) else { return };
    // MEM-FR-DFCS.
    let _ = memory.mark_used(&answer.facts.used_memory);
    let Some(spoken) = comments::spoken_part(&answer.body) else { return };
    // MEM-FR-RDYM: a turn that erased an entry tells what it erased.
    let changes = memory.events(&discussion.id).unwrap_or_default();
    let trigger = plan.trigger_comment_id.as_deref();
    let trigger = discussion.comments.iter().find(|c| Some(c.id.as_str()) == trigger);
    if erased_something(&changes, &plan.turn_id, trigger.map(|c| c.created_at.as_str())) {
        return;
    }
    let request = plan.request.input.iter().find(|s| s.tag == TAG_CURRENT_COMMENT);
    let episode = Episode {
        discussion_id: discussion.id.clone(),
        subject: subject_text(roots, &plan.origin),
        agent: plan.agent.nickname.clone(),
        at: String::new(),
        request: request.map(|s| without_writer(&s.body)).unwrap_or_default(),
        answer: spoken.trim().to_string(),
    };
    if let Err(error) = memory.note_turn(episode) {
        logging::log_warn(
            app,
            app.project_store::<TurnRegistry>().buffer(),
            &[Domain::Ai],
            "the episode of a turn could not be kept",
            log_fields! {
                "turnId" => &plan.turn_id, "code" => error.code(), "reason" => error.reason(),
            },
        );
    }
}

/// Whether the turn `turn_id`, which a comment of `asked_at` started, erased an
/// entry. The turn ids start again with each process, so an older turn can have
/// the same one, and its changes are older than that comment.
pub(super) fn erased_something(
    changes: &[MemoryEvent],
    turn_id: &str,
    asked_at: Option<&str>,
) -> bool {
    changes.iter().any(|e| {
        e.change == ChangeKind::Erased
            && e.turn_id.as_deref() == Some(turn_id)
            && asked_at.is_none_or(|asked| e.at.as_str() >= asked)
    })
}

/// MEM-FR-EJJB: review a discussion that the author resolved, in the
/// background, where an agent with a memory answered in it.
pub(crate) fn review_in_background<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    roots: OwnedRoots,
    discussion: comments::Discussion,
) -> Option<std::thread::JoinHandle<()>> {
    use tauri::Manager;
    if !crate::agent_memory::is_on(app) {
        return None;
    }
    let store = app.try_state::<GlobalSettingsStore>()?;
    let answered = discussion.comments.iter().any(|c| {
        matches!(&c.author, Participant::Agent { agent_id, .. }
            if agents::default_agent::has_memory(&store, agent_id))
    });
    if !answered {
        return None;
    }
    let app = app.clone();
    let review = move || review_now(&app, &roots, &discussion, &discussion.comments, None);
    Some(crate::project_scope::context::thread_spawn(review))
}

/// MEM-FR-DYDB: review the comments of a topic that was settled or dropped, in the
/// background.
pub(crate) fn review_topic_in_background<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    roots: OwnedRoots,
    topic: crate::conversation::topics::Topic,
) -> Option<std::thread::JoinHandle<()>> {
    if !crate::agent_memory::is_on(app) {
        return None;
    }
    let app = app.clone();
    let review = move || {
        use crate::conversation::{labels, topics};
        let Some(discussion) = topics::discussion_of(roots.borrowed(), &topic) else { return };
        let of_topic: Vec<comments::Comment> =
            labels::comments_of(&discussion, &topic.id).into_iter().cloned().collect();
        review_now(&app, &roots, &discussion, &of_topic, Some(&topic.id));
    };
    Some(crate::project_scope::context::thread_spawn(review))
}

/// [`review_in_background`] on the calling thread.
fn review_now<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    roots: &OwnedRoots,
    discussion: &comments::Discussion,
    of: &[comments::Comment],
    topic_id: Option<&str>,
) {
    use crate::agent_memory::{commands::emit_changed, model::Scope, ports::ReviewComment};
    let discussion_id = discussion.id.as_str();
    let is_factory = matches!(discussion.target, comments::DiscussionTarget::Factory { .. });
    let spent_on = is_factory.then(|| discussion.id.clone());
    // The default agent is the one with a memory, and the one that names topics.
    let owner = match default_identity(app) {
        Ok(owner) => owner,
        Err(reason) => return review_failed(app, discussion_id, "memory_unavailable", &reason),
    };
    let memory = crate::agent_memory::memory_for_review(app, &owner, roots, spent_on);
    // MEM-FR-MQNA: the comments alone, with no attachment and no material.
    let said: Vec<ReviewComment> = of
        .iter()
        .map(|c| ReviewComment {
            author: match &c.author {
                Participant::Agent { handle, .. } => handle.clone(),
                Participant::Human { login, .. } => login.clone(),
            },
            by_author: matches!(c.author, Participant::Human { .. }),
            at: c.created_at.clone(),
            text: comments::visible_body(&c.body).into_owned(),
        })
        .collect();
    let buffer = app.project_store::<TurnRegistry>().buffer();
    let reviewed = match topic_id {
        Some(topic_id) => memory.review_topic(discussion_id, topic_id, &said),
        None => memory.review(discussion_id, &said),
    };
    match reviewed {
        Ok(None) => {}
        Ok(Some(changes)) => {
            logging::log_info(
                app,
                buffer,
                &[Domain::Ai],
                "a discussion was reviewed for the agent memory",
                log_fields! { "discussionId" => discussion_id, "changes" => changes,
                "topic" => topic_id.is_some() },
            );
            if changes > 0 {
                // A review can change entries of both scopes.
                for scope in [Scope::Author, Scope::Project] {
                    emit_changed(app, &owner, scope, Some(discussion_id));
                }
            }
        }
        Err(error) => review_failed(app, discussion_id, error.code(), error.reason()),
    }
}

fn review_failed<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    discussion_id: &str,
    code: &str,
    reason: &str,
) {
    logging::log_warn(
        app,
        app.project_store::<TurnRegistry>().buffer(),
        &[Domain::Ai],
        "the review of a discussion for the agent memory failed",
        log_fields! { "discussionId" => discussion_id, "code" => code, "reason" => reason },
    );
}
