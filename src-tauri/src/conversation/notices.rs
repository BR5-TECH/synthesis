//! What a change of a topic owes: its events, its log record, and the review of
//! the memory (TPL-FR-HMRZ, TPL-FR-POYV, TPL-FR-ZJQX, CTL-FR-JQRS).
//!
//! The write path of a comment holds no application handle, and each caller of it
//! announces the comment right after the append. So the write path leaves a
//! notice here, and the announcement of the comment pays it.

use std::sync::{Mutex, PoisonError};

use crate::comments::TagFault;
use crate::logging::{log_info, log_warn, Domain, BUFFER};
use crate::project::OpenProject as _;
use crate::project_scope::events::EmitToProject as _;

/// TPL-FR-HMRZ.
pub const TOPICS_CHANGED: &str = "conversation-topics-changed";
/// CTL-FR-JQRS.
pub const TIMELINE_CHANGED: &str = "conversation-timeline-changed";

/// What one append of a comment, or one settlement, did to the topics.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Notice {
    /// The discussion whose announcement pays this.
    pub discussion_id: String,
    pub changed: bool,
    /// The topic is one of the Dashboard conversation.
    pub on_floor: bool,
    /// The topic that left the state `open`.
    pub closed: Option<String>,
    pub fault: Option<TagFault>,
    pub unwritten: bool,
}

impl Notice {
    pub fn of(discussion_id: &str) -> Self {
        Notice { discussion_id: discussion_id.to_string(), ..Notice::default() }
    }
}

static OWED: Mutex<Vec<Notice>> = Mutex::new(Vec::new());

pub fn put(notice: Notice) {
    if notice != Notice::of(&notice.discussion_id) {
        OWED.lock().unwrap_or_else(PoisonError::into_inner).push(notice);
    }
}

/// The notices of one discussion, one time.
pub fn take(discussion_id: &str) -> Vec<Notice> {
    let mut owed = OWED.lock().unwrap_or_else(PoisonError::into_inner);
    let (mine, others) =
        std::mem::take(&mut *owed).into_iter().partition(|n| n.discussion_id == discussion_id);
    *owed = others;
    mine
}

fn emit<R: tauri::Runtime>(app: &tauri::AppHandle<R>, event: &str) {
    // A dropped event costs a redraw, and the next read corrects it.
    let _ = app.emit_project(event, serde_json::json!({}));
}

pub fn emit_timeline_changed<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    emit(app, TIMELINE_CHANGED);
}

/// Pay each notice of `discussion_id`.
pub fn pay<R: tauri::Runtime>(app: &tauri::AppHandle<R>, discussion_id: &str) {
    let owed = take(discussion_id);
    if owed.is_empty() {
        return;
    }
    for notice in &owed {
        if let Some(fault) = notice.fault {
            log_warn(
                app,
                &BUFFER,
                &[Domain::Ai],
                "the topic tag of an answer could not be read",
                crate::log_fields! { "discussionId" => discussion_id, "fault" => fault.as_str() },
            );
        }
        if notice.unwritten {
            log_warn(
                app,
                &BUFFER,
                &[Domain::Backend],
                "a topic could not be written",
                crate::log_fields! { "discussionId" => discussion_id },
            );
        }
    }
    let changed = owed.iter().filter(|n| n.changed).count();
    if changed == 0 {
        return;
    }
    let closed: Vec<&String> = owed.iter().filter_map(|n| n.closed.as_ref()).collect();
    log_info(
        app,
        &BUFFER,
        &[Domain::Backend],
        "conversation topics changed",
        crate::log_fields! {
            "discussionId" => discussion_id, "changes" => changed, "closed" => closed.len(),
        },
    );
    emit(app, TOPICS_CHANGED);
    if owed.iter().any(|n| n.on_floor) {
        emit(app, TIMELINE_CHANGED);
    }
    for topic_id in closed {
        review(app, topic_id);
    }
}

/// TPL-FR-POYV: give the comments of a topic that closed to the review of the
/// memory, in the background.
fn review<R: tauri::Runtime>(app: &tauri::AppHandle<R>, topic_id: &str) {
    let Some(roots) = roots_of(app) else { return };
    let topic = super::topics::read(&roots.store).into_iter().find(|t| t.id == topic_id);
    if let Some(topic) = topic {
        crate::agent_conversations::review_topic_in_background(app, roots, topic);
    }
}

/// The roots of the open project, or `None` where none is open.
pub fn roots_of<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
) -> Option<crate::agent_conversations::OwnedRoots> {
    let project = app.open_project_state()?;
    let (worktree, store) = (project.require_root().ok()?, project.require_store().ok()?);
    let roots = crate::agent_conversations::OwnedRoots::new(worktree, store);
    Some(match project.require_synthesis_root() {
        Ok(synthesis) => roots.with_synthesis(synthesis),
        Err(_) => roots,
    })
}
