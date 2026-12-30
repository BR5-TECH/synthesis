//! The group marks of a running turn, for the comments its tools append.
//!
//! A Meta turn that ends on a question or a proposal appends that comment from a
//! tool, and the tool knows nothing about the group of its turn. The turn
//! registers its marks here, by conversation and agent, and the agent write path
//! adds them to every comment that agent appends into that conversation until the
//! turn clears them (AGC-FR-VDOO).

use std::sync::Mutex;

use super::*;

static MARKS: Mutex<Vec<(String, String, Vec<Attachment>)>> = Mutex::new(Vec::new());

fn key_of(by: &Participant) -> Option<&str> {
    match by {
        Participant::Agent { agent_id, .. } => Some(agent_id),
        Participant::Human { .. } => None,
    }
}

fn lock() -> std::sync::MutexGuard<'static, Vec<(String, String, Vec<Attachment>)>> {
    MARKS.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// AGC-FR-VDOO: the marks that the comments of `author` carry in `thread_id`,
/// until [`clear_turn_marks`]. A second call replaces the first.
pub fn set_turn_marks(thread_id: &str, author: &Participant, marks: Vec<Attachment>) {
    let Some(agent) = key_of(author) else { return };
    let mut all = lock();
    all.retain(|(thread, owner, _)| !(thread == thread_id && owner == agent));
    if !marks.is_empty() {
        all.push((thread_id.to_string(), agent.to_string(), marks));
    }
}

/// AGC-FR-VDOO: the end of the marks that [`set_turn_marks`] set.
pub fn clear_turn_marks(thread_id: &str, author: &Participant) {
    set_turn_marks(thread_id, author, Vec::new());
}

/// The attachments of a comment, and the marks of its author's turn that the
/// attachments do not already hold.
pub(super) fn with_turn_marks(
    thread_id: &str,
    by: &Participant,
    mut attachments: Vec<Attachment>,
) -> Vec<Attachment> {
    let Some(agent) = key_of(by) else { return attachments };
    let all = lock();
    let Some((_, _, marks)) =
        all.iter().find(|(thread, owner, _)| thread == thread_id && owner == agent)
    else {
        return attachments;
    };
    for mark in marks {
        let held =
            attachments.iter().any(|a| std::mem::discriminant(a) == std::mem::discriminant(mark));
        if !held {
            attachments.push(mark.clone());
        }
    }
    attachments
}

/// The cards that wait for the next comment of a turn: conversation, agent, card.
static CARDS: Mutex<Vec<(String, String, Attachment)>> = Mutex::new(Vec::new());

fn cards() -> std::sync::MutexGuard<'static, Vec<(String, String, Attachment)>> {
    CARDS.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// DRT-FR-FHKP: the next comment that `author` appends in `thread_id` carries `card`.
/// A tool calls this whose call does not end the turn.
pub fn add_turn_card(thread_id: &str, author: &Participant, card: Attachment) {
    if let Some(agent) = key_of(author) {
        cards().push((thread_id.to_string(), agent.to_string(), card));
    }
}

/// The cards of [`add_turn_card`], one time. The end of a turn that appended no
/// comment takes them too, so that no later turn shows them.
pub fn take_turn_cards(thread_id: &str, by: &Participant) -> Vec<Attachment> {
    let Some(agent) = key_of(by) else { return Vec::new() };
    let is_mine = |held: &mut (String, String, Attachment)| held.0 == thread_id && held.1 == agent;
    cards().extract_if(.., is_mine).map(|(_, _, card)| card).collect()
}

/// AGC-FR-YBJC: where the comments that the tools of a running turn append read
/// that turn's tool list from.
pub type ToolListSource = std::sync::Arc<dyn Fn() -> Vec<SavedToolCall> + Send + Sync>;

/// The source of each running turn: conversation, agent, turn, source.
type SourceEntry = (String, String, String, ToolListSource);

static SOURCES: Mutex<Vec<SourceEntry>> = Mutex::new(Vec::new());

fn sources() -> std::sync::MutexGuard<'static, Vec<SourceEntry>> {
    SOURCES.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// AGC-FR-YBJC: the tool list that the comments of `author` in `thread_id`
/// carry while `turn_id` runs, until [`clear_turn_tool_source`]. A later turn
/// of the same agent there takes the place of an earlier one.
pub fn set_turn_tool_source(
    thread_id: &str,
    author: &Participant,
    turn_id: &str,
    source: ToolListSource,
) {
    let Some(agent) = key_of(author) else { return };
    let mut all = sources();
    all.retain(|(thread, owner, turn, _)| {
        turn != turn_id && !(thread == thread_id && owner == agent)
    });
    all.push((thread_id.to_string(), agent.to_string(), turn_id.to_string(), source));
}

/// AGC-FR-YBJC: the end of the source of `turn_id`. The source of another turn
/// stays.
pub fn clear_turn_tool_source(turn_id: &str) {
    sources().retain(|(_, _, turn, _)| turn != turn_id);
}

/// AGC-FR-YBJC: the tool list of the running turn of `by` in `thread_id`, or
/// an empty list where no turn of that agent runs there. The source is read
/// after the lock is released, because it reads the turn registry.
pub fn turn_tool_list(thread_id: &str, by: &Participant) -> Vec<SavedToolCall> {
    let Some(agent) = key_of(by) else { return Vec::new() };
    let source = sources()
        .iter()
        .rev()
        .find(|(thread, owner, _, _)| thread == thread_id && owner == agent)
        .map(|(_, _, _, source)| std::sync::Arc::clone(source));
    source.map(|read| read()).unwrap_or_default()
}

/// AGC-FR-VDOO: the `advisors` mark of the running turn of `by` in
/// `thread_id`, for a question set that keeps it until its submission.
pub fn turn_advisors_mark(thread_id: &str, by: &Participant) -> Option<Attachment> {
    with_turn_marks(thread_id, by, Vec::new())
        .into_iter()
        .find(|mark| matches!(mark, Attachment::Advisors(_)))
}

/// The topic tag of the last reply of each running turn: conversation, agent, tag.
static TOPICS: Mutex<Vec<(String, String, TopicRead)>> = Mutex::new(Vec::new());

/// TPL-FR-EUOU: what the topic tag of a reply said. The tag is cut from the reply
/// when it arrives, so the next comment that this agent appends in `thread_id`
/// takes its label from here. [`TopicRead::None`] removes what waits.
pub fn set_turn_topic(thread_id: &str, author: &Participant, read: TopicRead) {
    let Some(agent) = key_of(author) else { return };
    let mut all = TOPICS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    all.retain(|(thread, owner, _)| !(thread == thread_id && owner == agent));
    if read != TopicRead::None {
        all.push((thread_id.to_string(), agent.to_string(), read));
    }
}

/// The tag of [`set_turn_topic`], one time.
pub fn take_turn_topic(thread_id: &str, by: &Participant) -> TopicRead {
    let Some(agent) = key_of(by) else { return TopicRead::None };
    let mut all = TOPICS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let at = all.iter().position(|(thread, owner, _)| thread == thread_id && owner == agent);
    at.map(|at| all.remove(at).2).unwrap_or_default()
}

/// The tokens of each running turn: conversation, agent, turn, usage.
static USAGE: Mutex<Vec<(String, String, String, AnswerUsage)>> = Mutex::new(Vec::new());

fn usages() -> std::sync::MutexGuard<'static, Vec<(String, String, String, AnswerUsage)>> {
    USAGE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// CMS-FR-HBDL: add the tokens of one call of the turn. The first call of a later turn of
/// the same agent there takes the place of an earlier turn.
pub fn add_turn_usage(thread_id: &str, author: &Participant, turn_id: &str, more: AnswerUsage) {
    let Some(agent) = key_of(author) else { return };
    let mut all = usages();
    let held = all.iter().position(|(_, _, turn, _)| turn == turn_id).map(|at| all.remove(at).3);
    let held = held.unwrap_or_default();
    all.retain(|(thread, owner, _, _)| !(thread == thread_id && owner == agent));
    let usage = AnswerUsage {
        input: held.input + more.input,
        cached_input: held.cached_input + more.cached_input,
        output: held.output + more.output,
    };
    all.push((thread_id.to_string(), agent.to_string(), turn_id.to_string(), usage));
}

/// The end of the turn.
pub fn clear_turn_usage(turn_id: &str) {
    usages().retain(|(_, _, turn, _)| turn != turn_id);
}

/// CMS-FR-HBDL: the facts of the comment that `by` appends in `thread_id` now.
pub(super) fn answer_facts(thread_id: &str, by: &Participant, read: &TopicRead) -> AnswerFacts {
    let Some(agent) = key_of(by) else { return AnswerFacts::default() };
    let used_memory = match read {
        TopicRead::Tag(tag) if crate::conversation::labels::labels_comments(by) => tag.used.clone(),
        _ => Vec::new(),
    };
    let usage = usages()
        .iter()
        .find(|(thread, owner, _, _)| thread == thread_id && owner == agent)
        .map(|(_, _, _, usage)| *usage);
    AnswerFacts { used_memory, usage }
}
