//! Ticket search (`TIX-ticket-index.md`): the local index of the GitHub issues
//! of a project, the sync that keeps it current, and its ranking.
//!
//! The setting is off by default (TIX-FR-XPPW). While it is off, this module
//! sends no request and stores nothing (TIX-FR-OSKX).

pub mod commands;
mod github;
mod index;
mod service;
mod store;
mod sync;

use serde::Serialize;
use tauri::{AppHandle, Manager, Runtime};

use crate::github_publication::records;
use crate::github_tokens::host::ERR_HOST_MISMATCH;
use crate::global_settings::GlobalSettingsStore;
use crate::project::{OpenProject, ProjectState};
use crate::project_scope::ProjectStores;

pub use github::{
    Body, Budget, Listed, Listing, Page, Repository, SourceError, TicketSource, TicketSourceSeam,
};
pub use service::{Mounted, TicketSearch, TICKET_SEARCH_CHANGED};

use store::meta;

/// TIX-FR-YQRB: the project has no usable GitHub token.
pub const ERR_NO_TOKEN: &str = "no_github_token";
pub const ERR_NO_PROJECT: &str = "no_project_open";
/// TIX-FR-ZYEO: the index holds no ticket with this number and a safe address.
pub const ERR_NOT_INDEXED: &str = "ticket_not_indexed";

/// TIX-FR-KCRW: one ticket of a search result.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct TicketHit {
    pub number: u64,
    pub title: String,
    /// `open` or `closed`.
    pub state: String,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub issue_type: Option<String>,
    pub url: String,
    pub passage: String,
}

impl TicketHit {
    /// SCC-FR-TOFX: `#<number> · <state> · <Type>`.
    pub fn label(&self) -> String {
        let label = format!("#{} · {}", self.number, self.state);
        match &self.issue_type {
            Some(issue_type) => format!("{label} · {issue_type}"),
            None => label,
        }
    }
}

/// TKS-FR-IGTZ, SCC-FR-WQTR: why a search cannot show that a ticket does not
/// exist.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexGap {
    pub complete: bool,
    pub failed: bool,
    pub last_success_at: Option<String>,
}

/// The hits of one search, and the gap of the index where it has one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Answer {
    pub hits: Vec<TicketHit>,
    pub gap: Option<IndexGap>,
}

/// One typed error with its displayable text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct TicketError {
    pub code: String,
    pub message: String,
}

/// TIX-FR-OQNE: the index state.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TicketSearchState {
    pub enabled: bool,
    pub ticket_count: u64,
    pub last_success_at: Option<String>,
    pub complete: bool,
    pub last_error: Option<TicketError>,
    pub updating: bool,
}

/// The text of a code that has no text of its own.
const GENERAL_MESSAGE: &str = "The update of the tickets failed.";

/// The text of a typed error (TIX-FR-YQRB), with what the author can do.
fn message_of(code: &str) -> String {
    // AAP-FR-LRTC: a refused certificate names its host and its cause.
    if let Some(failure) = crate::tls::TlsFailure::parse_wire(code) {
        return failure.describe();
    }
    match code {
        ERR_NO_TOKEN => {
            "The project has no GitHub token. Choose one in Settings → Project basics → Project."
        }
        records::ERR_TOKEN_UNAVAILABLE => {
            "No GitHub token is available for this project. Add or choose one in \
             Settings → Project basics → Project."
        }
        ERR_HOST_MISMATCH => {
            "The GitHub token is for another host than the repository. Choose a token of this \
             host in \
             Settings → Project basics → Project."
        }
        records::ERR_NO_REMOTE => "This repository has no remote. Add a remote on GitHub.",
        records::ERR_NO_GITHUB_REMOTE => {
            "No remote of this repository is on a GitHub host. Add a remote on GitHub."
        }
        records::ERR_ISSUES_INACCESSIBLE => {
            "The GitHub token cannot read the issues of this repository. Use a token with \
             access to the issues."
        }
        records::ERR_ISSUES_CREATE_FORBIDDEN => {
            "The GitHub token cannot change issues in this repository. Use a token with write \
             access to the issues."
        }
        records::ERR_ISSUES_DISABLED => {
            "Issues are disabled in this GitHub repository. Turn them on in the settings of the \
             repository."
        }
        sync::ERR_RATE_LIMITED => {
            "GitHub limits the rate. The update continues when GitHub permits it."
        }
        github::ERR_UNREACHABLE => "GitHub cannot be reached. Check the network.",
        github::ERR_REQUEST_FAILED => {
            "GitHub refused the request. Check that the token can read the issues."
        }
        store::ERR_STORE_UNAVAILABLE => {
            "The local ticket store cannot be used. Turn ticket search off and on to make it \
             again."
        }
        _ => GENERAL_MESSAGE,
    }
    .to_string()
}

fn time_of(seconds: Option<i64>) -> Option<String> {
    chrono::DateTime::from_timestamp(seconds?, 0)
        .map(|at| at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
}

/// The open project with its store, or `None`.
fn mounted_of(project: &ProjectState) -> Option<Mounted> {
    project.root()?;
    Some(Mounted { key: project.slot_key(), dir: project.require_store().ok()? })
}

/// TIX-FR-XPPW: whether the author turned ticket search on for this project.
fn stored_switch<R: Runtime>(app: &AppHandle<R>, key: &str) -> bool {
    app.try_state::<GlobalSettingsStore>()
        .is_some_and(|settings| settings.load_ticket_search(key).unwrap_or(false))
}

/// Mount the open project and give its service (TIX-FR-DZLE, TIX-FR-FMIK).
fn mount<R: Runtime>(app: &AppHandle<R>) -> Result<TicketSearch, String> {
    let service = app.try_project_store::<TicketSearch>().ok_or(ERR_NO_PROJECT)?;
    let project = app.open_project_state().ok_or(ERR_NO_PROJECT)?;
    let read = || {
        let mounted = mounted_of(&project)?;
        let enabled = stored_switch(app, &mounted.key);
        Some((mounted, enabled))
    };
    if service.mount(read)? {
        service.ensure_worker(app);
    }
    Ok(service.inner().clone())
}

/// TIX-FR-DZLE: a content root was mounted, at project open and at a change of
/// the worktree.
pub fn on_content_root_mounted<R: Runtime>(app: &AppHandle<R>) {
    // A project that cannot be mounted has no ticket search.
    let _ = mount(app);
}

/// The project closed.
pub fn on_project_closed<R: Runtime>(app: &AppHandle<R>) {
    if let Some(service) = app.try_project_store::<TicketSearch>() {
        service.unmount();
    }
}

/// TIX-FR-DZLE: a GitHub scan started or the publication remote changed. It
/// does not wait for the update (TIX-FR-CYZI).
pub fn request_update<R: Runtime>(app: &AppHandle<R>) {
    if let Some(service) = app.try_project_store::<TicketSearch>() {
        service.request_update();
        service.ensure_worker(app);
    }
}

/// TIX-FR-CFFC: the status of the embeddings changed.
pub fn on_embeddings_changed<R: Runtime>(app: &AppHandle<R>) {
    let (Some(service), Some(embeddings)) = (
        app.try_project_store::<TicketSearch>(),
        app.try_project_store::<crate::embeddings::EmbeddingsService>(),
    ) else {
        return;
    };
    if !service.enabled() {
        return;
    }
    if let Some(model) = embeddings.working_model() {
        service.request_embedding(&model);
    }
}

/// TKS-FR-MDLO: whether agents and the search bar have ticket search now.
pub fn is_on<R: Runtime>(app: &AppHandle<R>) -> bool {
    app.try_project_store::<TicketSearch>().is_some_and(|service| service.enabled())
}

/// TIX-FR-OZTH: search the index of the open project. `None` while ticket
/// search is off (TIX-FR-OSKX).
pub fn search<R: Runtime>(
    app: &AppHandle<R>,
    query: &str,
    limit: usize,
) -> Result<Option<Answer>, String> {
    let Some(service) = app.try_project_store::<TicketSearch>() else {
        return Ok(None);
    };
    let Some(hits) = service.rank(app, query, limit)? else {
        return Ok(None);
    };
    Ok(Some(Answer { hits, gap: gap(&service)? }))
}

/// The gap of an index that is not complete or whose last update failed.
fn gap(service: &TicketSearch) -> Result<Option<IndexGap>, String> {
    let held = service.read_current(|s| {
        Ok((
            s.meta(meta::COMPLETE)?.is_some(),
            s.meta(meta::LAST_ERROR)?.is_some(),
            s.number(meta::LAST_SUCCESS)?,
        ))
    })?;
    let (complete, failed, last_success) = held.unwrap_or_default();
    Ok((!complete || failed).then(|| IndexGap {
        complete,
        failed,
        last_success_at: time_of(last_success),
    }))
}

/// TIX-FR-OQNE: the state of the index of the open project.
fn state<R: Runtime>(app: &AppHandle<R>) -> Result<TicketSearchState, String> {
    let service = mount(app)?;
    let mut state = TicketSearchState {
        enabled: service.enabled(),
        updating: service.updating(),
        ..TicketSearchState::default()
    };
    let held = service.read_current(|s| {
        Ok((
            s.count()?,
            s.number(meta::LAST_SUCCESS)?,
            s.meta(meta::COMPLETE)?.is_some(),
            s.meta(meta::LAST_ERROR)?,
        ))
    })?;
    if let Some((count, last_success, complete, error)) = held {
        state.ticket_count = count;
        state.last_success_at = time_of(last_success);
        state.complete = complete;
        state.last_error = error.map(|code| TicketError { message: message_of(&code), code });
    }
    Ok(state)
}

#[cfg(test)]
pub(crate) mod tests;
