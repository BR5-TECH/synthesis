//! FDS-FR-IWBN, FDS-FR-YEGZ, AGC-FR-NNBD: who answers a comment of a
//! `factory` discussion. A comment that addresses agents by nickname starts
//! their turns as in each other discussion, and the surface does that. A
//! comment that addresses no agent starts one turn of the agent of the role
//! slot of its surface, and this module does that. A slot agent that is not
//! available refuses the turn with `slot_agent_unavailable`: a Synthesis
//! notice in the thread names the slot, and the comment stays.

use tauri::{AppHandle, Runtime};

use crate::comments::{self, Discussion, FactorySlot, Participant};
use crate::logging::{log_info, log_warn, Domain, BUFFER};
use crate::project::OpenProject as _;

use super::slot_agent;

/// AGC contract surface: the refusal of a slot turn.
pub const FAIL_SLOT_AGENT_UNAVAILABLE: &str = "slot_agent_unavailable";

/// The characters that end a nickname after an `@` in a comment.
fn ends_nickname(c: char) -> bool {
    c.is_whitespace() || matches!(c, ',' | '.' | ';' | ':' | '!' | '?' | ')' | ']' | '"' | '\'')
}

/// FDS-FR-IWBN: whether `body` addresses an agent of `nicknames` by an
/// `@nickname`, or every agent by `@all`. Pure.
pub fn addresses_agent(body: &str, nicknames: &[String]) -> bool {
    body.char_indices().filter(|(_, c)| *c == '@').any(|(at, _)| {
        let before = body[..at].chars().last();
        if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
            return false;
        }
        let rest = &body[at + 1..];
        let token: String = rest.chars().take_while(|c| !ends_nickname(*c)).collect();
        !token.is_empty()
            && (token.eq_ignore_ascii_case(crate::agents::RESERVED_NICKNAME)
                || nicknames.iter().any(|n| n.eq_ignore_ascii_case(&token)))
    })
}

/// FDS-FR-YEGZ: the words of the notice of a slot that has no available
/// agent.
pub fn slot_notice(slot: FactorySlot) -> String {
    format!(
        "No agent can answer: the {} slot has no available agent ({FAIL_SLOT_AGENT_UNAVAILABLE}). Choose an available agent for the slot in the Factory settings, or address an agent by its nickname.",
        slot.as_str()
    )
}

pub(crate) fn nicknames<R: Runtime>(app: &AppHandle<R>) -> Vec<String> {
    let Ok(root) = crate::factory::settings::project_root(app) else { return Vec::new() };
    let key = app.open_project_state().map(|p| p.slot_key()).unwrap_or_default();
    crate::factory::orchestrator::roles::roster(app, &root, &key)
        .into_iter()
        .map(|a| a.agent.nickname)
        .collect()
}

/// CMS-FR-EAJZ, CTA-FR-RNUX: [`route_comment`], unless the author asked for no
/// answer.
pub fn route_author_comment<R: Runtime>(
    app: &AppHandle<R>,
    discussion: &Discussion,
    comment_id: &str,
    no_answer: Option<bool>,
) {
    if no_answer != Some(true) {
        route_comment(app, discussion, comment_id);
    }
}

/// FDS-FR-IWBN: route the comment `comment_id` that the author added to a
/// `factory` discussion. A discussion of any other owner, an agent comment,
/// and a comment that addresses an agent start nothing here.
pub fn route_comment<R: Runtime>(app: &AppHandle<R>, discussion: &Discussion, comment_id: &str) {
    if discussion.target.factory_owner().is_none() {
        return;
    }
    let Some(comment) = discussion.comments.iter().find(|c| c.id == comment_id) else { return };
    if !matches!(comment.author, Participant::Human { .. }) {
        return;
    }
    // FDS-FR-FZIK: an external agent is addressed by the name of its connection.
    let mut names = nicknames(app);
    names.extend(crate::external_agents::connection_names(app));
    if addresses_agent(&comment.body, &names) {
        return;
    }
    // The outcome is logged by the dispatch.
    let _ = dispatch_slot_turn(app, discussion, comment_id);
}

/// FDS-FR-IWBN: route the answers to the question set `set_id`, of which
/// `comment_id` is the last one. They continue with the agents that the author
/// named in the thread, whom the surface dispatches, and go to the slot where
/// there are none. Answers that name an external agent are for that agent alone
/// (FDS-FR-FZIK).
pub fn route_answers<R: Runtime>(
    app: &AppHandle<R>,
    discussion: &Discussion,
    set_id: &str,
    comment_id: &str,
) {
    if discussion.target.factory_owner().is_none() {
        return;
    }
    let names = nicknames(app);
    let by_author = |c: &&comments::Comment| matches!(c.author, Participant::Human { .. });
    let mut said = discussion.comments.iter().filter(by_author);
    let external = crate::external_agents::connection_names(app);
    let answers = format!("{set_id}:");
    let elsewhere = |c: &comments::Comment| {
        addresses_agent(&c.body, &names)
            || (c.id.starts_with(&answers) && addresses_agent(&c.body, &external))
    };
    if !said.any(elsewhere) {
        // The outcome is logged by the dispatch.
        let _ = dispatch_slot_turn(app, discussion, comment_id);
    }
}

/// AGC-FR-NNBD: start the turn of the slot agent of the discussion's surface
/// for the comment `comment_id`. Answers the turn id, or the failure code. A
/// slot with no available agent posts the notice of FDS-FR-YEGZ.
pub fn dispatch_slot_turn<R: Runtime>(
    app: &AppHandle<R>,
    discussion: &Discussion,
    comment_id: &str,
) -> Result<String, String> {
    let Some((surface, _)) = discussion.target.factory_owner() else {
        return Err(comments::ERR_INVALID_FACTORY_TARGET.to_string());
    };
    let slot = surface.slot();
    let project = app.open_project_state().ok_or_else(|| "no_project_open".to_string())?;
    let worktree = project.require_root()?;
    let synthesis = project.require_synthesis_root()?;
    let store = project.require_store()?;
    let key = project.slot_key();
    drop(project);
    let agent = slot_agent(app, slot);
    let outcome = match &agent {
        None => Err(FAIL_SLOT_AGENT_UNAVAILABLE.to_string()),
        Some(agent) => crate::agent_conversations::dispatch_impl(
            app,
            crate::agent_conversations::Roots::new(&worktree, &store).with_synthesis(&synthesis),
            &key,
            &agent.nickname,
            crate::agent_conversations::ConversationOrigin::of(discussion),
            comment_id,
        )
        .map(|turn| turn.id)
        .map_err(|e| match e.as_str() {
            crate::agent_conversations::FAIL_AGENT_NOT_FOUND
            | crate::agent_conversations::FAIL_AGENT_UNAVAILABLE => {
                FAIL_SLOT_AGENT_UNAVAILABLE.to_string()
            }
            _ => e,
        }),
    };
    match &outcome {
        Ok(_) => log_info(
            app,
            &BUFFER,
            &[Domain::Ai, Domain::Backend],
            "factory slot turn dispatched",
            crate::log_fields! { "surface" => surface.as_str(), "slot" => slot.as_str() },
        ),
        Err(code) => {
            log_warn(
                app,
                &BUFFER,
                &[Domain::Ai, Domain::Backend],
                "factory slot turn refused",
                crate::log_fields! {
                    "surface" => surface.as_str(),
                    "slot" => slot.as_str(),
                    "code" => code,
                },
            );
            if code == FAIL_SLOT_AGENT_UNAVAILABLE {
                post_notice(app, &store, discussion, slot);
            }
        }
    }
    outcome
}

/// FDS-FR-YEGZ: the turn notice in the thread. The comment of the author
/// stays.
fn post_notice<R: Runtime>(
    app: &AppHandle<R>,
    store: &crate::fs::RootFs,
    discussion: &Discussion,
    slot: FactorySlot,
) {
    let by = Participant::synthesis();
    let at = crate::notes::now_rfc3339();
    let appended = comments::append_agent_comment_with(
        store,
        discussion.log_ref(),
        &discussion.id,
        crate::notes::new_note_id(),
        slot_notice(slot),
        Vec::new(),
        comments::Stamp { by: &by, at: &at },
    );
    match appended {
        Ok(thread) => comments::emit_discussion_changed(app, &thread),
        Err(code) => log_warn(
            app,
            &BUFFER,
            &[Domain::Backend],
            "factory slot notice not posted",
            crate::log_fields! { "code" => code },
        ),
    }
}
