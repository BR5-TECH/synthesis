//! The Tauri commands of the topics (`TPL-conversation-topics.md`) and of the
//! timeline (`CTL-conversation-timeline.md`). Each one is a thin shell over its
//! `_impl` function.

use std::collections::HashMap;
use std::time::Instant;

use tauri::{AppHandle, Runtime};

use super::decisions::{self, Decided, DecisionEntry, DecisionKind, DecisionSubject, SubjectKind};
use super::groups::{group_of, GroupedEntry, OnlyTasks};
use super::notices::{self, Notice};
use super::pages::{self, DiscussionPage};
use super::timeline::{self, TimelineDay, TimelineInputs};
use super::topics::{self, Topic};
use super::Place;
use crate::agent_conversations::OwnedRoots;
use crate::comments::{self, DiscussionTarget, FactorySurface};
use crate::logging::{log_debug, log_warn, Domain, Fields, BUFFER};

/// TPL-FR-TAVS, CTL-FR-BRKM.
pub const ERR_NO_PROJECT_OPEN: &str = "no_project_open";

/// Run one operation on the roots of the open project, and log its outcome, its
/// duration, and the fields that `counts` reads from its answer.
fn operation<R: Runtime, T>(
    app: &AppHandle<R>,
    name: &'static str,
    run: impl FnOnce(&OwnedRoots) -> Result<T, String>,
    counts: impl FnOnce(&T) -> Fields,
) -> Result<T, String> {
    let started = Instant::now();
    let answer =
        notices::roots_of(app).ok_or_else(|| ERR_NO_PROJECT_OPEN.to_string()).and_then(|r| run(&r));
    let elapsed = started.elapsed().as_millis() as u64;
    match &answer {
        Ok(answer) => {
            let mut fields = counts(answer);
            fields.insert("operation".to_string(), serde_json::json!(name));
            fields.insert("elapsedMs".to_string(), serde_json::json!(elapsed));
            log_debug(app, &BUFFER, &[Domain::Backend], "conversation operation done", fields);
        }
        Err(code) => log_warn(
            app,
            &BUFFER,
            &[Domain::Backend],
            "conversation operation refused",
            crate::log_fields! { "operation" => name, "code" => code, "elapsedMs" => elapsed },
        ),
    }
    answer
}

/// TPL-FR-UYFW: `list_open_topics()`.
pub fn list_open_topics_impl<R: Runtime>(app: &AppHandle<R>) -> Result<Vec<Topic>, String> {
    operation(
        app,
        "list_open_topics",
        |roots| Ok(topics::open_topics(roots.borrowed())),
        |topics| crate::log_fields! { "topics" => topics.len() },
    )
}

/// TPL-FR-QHKG: `drop_conversation_topic(topic_id)`. A question set goes with the
/// topic that it belongs to (DCC-FR-PVGX): the one that it was recorded with, else
/// the newest open topic of its discussion.
pub fn drop_topic_impl<R: Runtime>(app: &AppHandle<R>, topic_id: &str) -> Result<Topic, String> {
    let (topic, owns_set) = operation(
        app,
        "drop_conversation_topic",
        |roots| {
            let roots = roots.borrowed();
            let before = topics::read(roots.store);
            let topic = topics::drop_open(roots.store, topic_id)?;
            let place = topics::place_of(roots.synthesis, &topic.target);
            let open_here =
                before.iter().filter(|t| t.is_open() && t.discussion_id == topic.discussion_id);
            let newest = open_here.max_by(|a, b| a.last_at.cmp(&b.last_at));
            let set =
                comments::read_question_set(roots.store, roots.worktree, &topic.discussion_id);
            let of = set.and_then(|set| set.topic_id).or_else(|| newest.map(|t| t.id.clone()));
            Ok((Topic { place, ..topic }, of.as_deref() == Some(topic_id)))
        },
        |_| Fields::new(),
    )?;
    if owns_set {
        close_question_set(app, &topic.discussion_id);
    }
    notices::put(Notice {
        changed: true,
        on_floor: topic.target.is_floor(),
        ..Notice::of(&topic.discussion_id)
    });
    notices::pay(app, &topic.discussion_id);
    let subject = DecisionSubject::new(SubjectKind::Topic, &topic.id, &topic.title);
    let words = format!("You do not need this any more: {}", topic.title);
    let place = Place { discussion_id: Some(topic.discussion_id.clone()), ..Place::default() };
    decisions::record_author_decision(
        app,
        Decided::new(DecisionKind::Topic, subject, words, place),
    );
    Ok(topic)
}

/// Remove the question set of a discussion, where it holds one. The topic is
/// dropped already, so a failure is one log record.
fn close_question_set<R: Runtime>(app: &AppHandle<R>, discussion_id: &str) {
    let Some(roots) = notices::roots_of(app) else { return };
    let (store, worktree) = (&roots.store, &roots.worktree);
    let Some(set) = comments::read_question_set(store, worktree, discussion_id) else { return };
    let gone =
        comments::delete_discussion_question_set(app, store, worktree, discussion_id, &set.set_id);
    if gone.is_ok() {
        // The turn that asked waits for no answer any more.
        crate::agent_conversations::retire_awaiting_for_thread(app, discussion_id);
    } else {
        log_warn(
            app,
            &BUFFER,
            &[Domain::Backend],
            "the question set of a dropped topic could not be removed",
            crate::log_fields! { "code" => "question_set_not_removed" },
        );
    }
}

/// CTL-FR-KKAR: the name of each task, by its id. The tasks are read only where a
/// topic is about one.
fn task_names(roots: &OwnedRoots, topics: &[Topic]) -> HashMap<String, String> {
    if !topics.iter().any(|t| matches!(t.target, DiscussionTarget::Task { .. })) {
        return HashMap::new();
    }
    let tasks = crate::tasks::list_tasks_impl(&roots.synthesis).tasks;
    // A task whose record can not be read has its id for a name.
    tasks.into_iter().filter(|t| t.name != t.id).map(|t| (t.id, t.name)).collect()
}

/// CTL-FR-XVQH: `load_conversation_timeline()`.
pub fn load_timeline_impl<R: Runtime>(app: &AppHandle<R>) -> Result<Vec<TimelineDay>, String> {
    operation(
        app,
        "load_conversation_timeline",
        |roots| {
            let all = comments::fold_factory_discussions(&roots.store, FactorySurface::Floor, None);
            let current = comments::newest_unresolved(&all);
            let started = current.map(|d| d.created_at.as_str());
            let older = all.iter().any(|d| Some(d.created_at.as_str()) < started);
            let (topics, entries) = (topics::read(&roots.store), decisions::read(&roots.store));
            let inputs = TimelineInputs {
                conversation: current,
                older_conversation: older,
                topics: &topics,
                open: &topics::open_topics(roots.borrowed()).into_iter().map(|t| t.id).collect(),
                task_names: &task_names(roots, &topics),
                entries: &entries,
                only_tasks: &OnlyTasks::read(app, roots, &entries),
            };
            Ok(timeline::days(&inputs, &timeline::local_date))
        },
        |days| {
            let marks: usize = days.iter().map(|d| d.marks.len()).sum();
            crate::log_fields! { "days" => days.len(), "marks" => marks }
        },
    )
}

/// CTL-FR-TXES: `read_discussion_page(discussion_id, before?, around?, limit)`.
pub fn read_page_impl<R: Runtime>(
    app: &AppHandle<R>,
    discussion_id: &str,
    before: Option<&str>,
    around: Option<&str>,
    limit: usize,
) -> Result<DiscussionPage, String> {
    operation(
        app,
        "read_discussion_page",
        |roots| {
            let discussion = decisions::find_discussion(roots.borrowed(), discussion_id)
                .ok_or(pages::ERR_UNKNOWN_DISCUSSION)?;
            pages::page(&discussion, before, around, limit)
        },
        |page| {
            crate::log_fields! {
                "comments" => page.comments.len(), "earlier" => page.earlier, "later" => page.later,
            }
        },
    )
}

/// CTL-FR-EMMK: `list_decisions(from, to)`.
pub fn list_decisions_impl<R: Runtime>(
    app: &AppHandle<R>,
    from: &str,
    to: Option<&str>,
) -> Result<Vec<GroupedEntry>, String> {
    operation(
        app,
        "list_decisions",
        |roots| {
            let entries = decisions::between(decisions::read(&roots.store), from, to);
            let topics = topics::read(&roots.store);
            let only_tasks = OnlyTasks::read(app, roots, &entries);
            let grouped = |entry: DecisionEntry| GroupedEntry {
                group: group_of(&entry, &topics, &only_tasks),
                entry,
            };
            Ok(entries.into_iter().map(grouped).collect())
        },
        |entries: &Vec<GroupedEntry>| crate::log_fields! { "entries" => entries.len() },
    )
}

/// TPL-FR-UYFW: `"list open topics"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn list_open_topics(app: crate::runtime::AppHandle) -> Result<Vec<Topic>, String> {
    list_open_topics_impl(&app)
}

/// TPL-FR-QHKG: `"drop conversation topic (topic_id)"`. No agent tool reaches it.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn drop_conversation_topic(
    app: crate::runtime::AppHandle,
    topic_id: String,
) -> Result<Topic, String> {
    drop_topic_impl(&app, &topic_id)
}

/// CTL-FR-XVQH: `"load conversation timeline"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn load_conversation_timeline(
    app: crate::runtime::AppHandle,
) -> Result<Vec<TimelineDay>, String> {
    load_timeline_impl(&app)
}

/// CTL-FR-TXES: `"read discussion page (discussion_id, before, around, limit)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn read_discussion_page(
    app: crate::runtime::AppHandle,
    discussion_id: String,
    before: Option<String>,
    around: Option<String>,
    limit: usize,
) -> Result<DiscussionPage, String> {
    read_page_impl(&app, &discussion_id, before.as_deref(), around.as_deref(), limit)
}

/// CTL-FR-EMMK: `"list decisions (from, to)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn list_decisions(
    app: crate::runtime::AppHandle,
    from: String,
    to: Option<String>,
) -> Result<Vec<GroupedEntry>, String> {
    list_decisions_impl(&app, &from, to.as_deref())
}
