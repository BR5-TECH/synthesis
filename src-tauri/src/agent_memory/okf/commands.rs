//! The Tauri commands of the exchange (OKF contract surface). The author alone calls them:
//! no agent has a tool for them (OKF-FR-VLFU).

use std::path::{Path, PathBuf};
use std::time::Instant;

use serde::Serialize;
use tauri::{AppHandle, Runtime};

use super::reading::Concept;
use super::{read_bundle, write_bundle, Bundle, BundleError};
use crate::actors::{present_person, Actor};
use crate::agent_conversations::dreaming::stop_dream;
use crate::agent_memory::commands::{emit_changed, memory};
use crate::agent_memory::core::{Chosen, Imports, Incoming, Outcome, Undone};
use crate::agent_memory::model::{Kind, MemoryEntry, Person, Scope, Status, MAX_BODY_CHARS};
use crate::agent_memory::AgentMemory;
use crate::fs::{FsAccessState, UserChosenPath};
use crate::log_fields;
use crate::logging::{log_info, log_warn, Domain, LogSink, BUFFER};
use crate::project::ProjectState;
use crate::project_scope::Scoped;

#[derive(Debug, Serialize)]
pub struct Exported {
    pub path: String,
    pub count: usize,
}

/// OKF contract surface `ImportPreview`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreview {
    pub title: Option<String>,
    pub okf_version: Option<String>,
    pub digest: String,
    pub concepts: Vec<PreviewedConcept>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewedConcept {
    pub path: String,
    pub title: String,
    pub body: String,
    pub kind: Kind,
    #[serde(rename = "type")]
    pub of_type: String,
    pub outcome: Outcome,
    pub reason: Option<&'static str>,
    pub similar_to: Vec<String>,
    /// OKF-FR-ACNV.
    pub rule: bool,
    pub people: Vec<Person>,
    pub writer: Option<Actor>,
    pub keys_left_out: bool,
}

/// OKF-FR-XVPN: the outcome and the counts, with no path and no text.
fn logged<R: Runtime, T>(
    app: &AppHandle<R>,
    operation: &'static str,
    started: Instant,
    outcome: Result<T, String>,
    count: impl Fn(&T) -> usize,
) -> Result<T, String>
where
    AppHandle<R>: LogSink,
{
    let elapsed = started.elapsed().as_millis() as u64;
    let domains = [Domain::Backend];
    match &outcome {
        Ok(done) => log_info(
            app,
            &BUFFER,
            &domains,
            "agent memory exchange",
            log_fields! { "operation" => operation, "entries" => count(done), "elapsedMs" => elapsed },
        ),
        Err(code) => log_warn(
            app,
            &BUFFER,
            &domains,
            "agent memory exchange refused",
            log_fields! { "operation" => operation, "code" => code, "elapsedMs" => elapsed },
        ),
    }
    outcome
}

fn refusal(error: BundleError) -> String {
    error.code().to_string()
}

/// OKF-FR-VLFU, OKF-FR-STEP: the entries of one scope, with each person as it is shown now
/// (ACI-FR-BKOI).
pub(super) fn exported(
    memory: &AgentMemory,
    scope: Scope,
    include_inactive: bool,
) -> Result<Vec<MemoryEntry>, String> {
    if !memory.is_on() {
        // OKF-FR-ANOV: an empty file would look like a copy of the memory.
        return Err(crate::agent_memory::model::MemoryError::Off.code().to_string());
    }
    let status = (!include_inactive).then_some(Status::Active);
    let list = memory.list(scope, status, None).map_err(|error| error.code().to_string())?;
    Ok(list.into_iter().map(|recalled| recalled.entry).collect())
}

fn index_words(scope: Scope) -> (&'static str, &'static str) {
    match scope {
        Scope::Author => (
            "What Gerald knows about the author",
            "Preferences, decisions, and facts about the author, from the memory of Synthesis.",
        ),
        Scope::Project => (
            "What Gerald knows about the project",
            "Decisions and facts of the project, from the memory of Synthesis.",
        ),
    }
}

/// OKF-FR-TJQB. In a remote environment, the laptop takes the file from the host.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn export_agent_memory<R: Runtime>(
    owner: String,
    scope: Scope,
    include_inactive: bool,
    destination: String,
    app: AppHandle<R>,
    access: tauri::State<'_, FsAccessState>,
    project: Scoped<'_, ProjectState>,
) -> Result<Exported, String> {
    let started = Instant::now();
    let run = || {
        let chosen = UserChosenPath::from_frontend_response(PathBuf::from(&destination))
            .ok_or_else(|| refusal(BundleError::InvalidDestination))?;
        let memory = memory(&app, &project, &owner, Some(scope))?;
        let entries = exported(&memory, scope, include_inactive)?;
        let (title, about) = index_words(scope);
        let bytes = write_bundle(title, about, &entries).map_err(refusal)?;
        let failed = || refusal(BundleError::WriteFailed);
        let access = access.get().ok_or_else(failed)?;
        access.write_bytes_at_user_choice(&chosen, &bytes).map_err(|_| failed())?;
        Ok(Exported { path: destination.clone(), count: entries.len() })
    };
    logged(&app, "export", started, run(), |done| done.count)
}

/// The entries of a bundle that the memory can judge.
fn incoming(bundle: &Bundle) -> Vec<Incoming> {
    let fit = bundle.concepts.iter().filter(|concept| concept.refused.is_none());
    fit.map(|concept| concept.entry.clone()).collect()
}

fn previewed(
    concept: &Concept,
    outcome: Outcome,
    reason: Option<&'static str>,
    similar_to: Vec<String>,
) -> PreviewedConcept {
    let entry = &concept.entry;
    PreviewedConcept {
        path: entry.key.clone(),
        title: entry.title.clone(),
        // A text that is too long is not shown, and one that looks like a secret neither.
        body: match reason {
            None => entry.body.chars().take(MAX_BODY_CHARS).collect(),
            Some(_) => String::new(),
        },
        kind: entry.kind,
        of_type: concept.of_type.clone(),
        outcome,
        reason,
        similar_to,
        rule: matches!(entry.kind, Kind::Preference | Kind::Practice),
        people: entry.more.people.clone(),
        writer: entry.written.actor.clone(),
        keys_left_out: concept.keys_left_out,
    }
}

/// OKF-FR-QFAG: what an import of this bundle would do.
pub(super) fn preview(
    memory: &AgentMemory,
    scope: Scope,
    bundle: &Bundle,
) -> Result<ImportPreview, String> {
    let judged =
        memory.check_import(scope, &incoming(bundle)).map_err(|error| error.code().to_string())?;
    let mut judged = judged.into_iter();
    let concepts = bundle.concepts.iter().map(|concept| match concept.refused {
        Some(why) => previewed(concept, Outcome::Skipped, Some(why), Vec::new()),
        None => {
            let seen = judged.next().expect("one judgement for each entry");
            previewed(concept, seen.outcome, seen.reason, seen.related)
        }
    });
    Ok(ImportPreview {
        concepts: concepts.collect(),
        title: bundle.title.clone(),
        okf_version: bundle.version.clone(),
        digest: bundle.digest.clone(),
    })
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn preview_agent_memory_import<R: Runtime>(
    owner: String,
    scope: Scope,
    path: String,
    app: AppHandle<R>,
    project: Scoped<'_, ProjectState>,
) -> Result<ImportPreview, String> {
    let started = Instant::now();
    let run = || {
        let memory = memory(&app, &project, &owner, Some(scope))?;
        let bundle =
            read_bundle(Path::new(&path), &crate::notes::now_rfc3339()).map_err(refusal)?;
        preview(&memory, scope, &bundle)
    };
    logged(&app, "preview", started, run(), |done| done.concepts.len())
}

/// OKF-FR-FKNG: the selected concepts, where the bundle is still the one of the preview.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
#[allow(clippy::too_many_arguments)] // Reason: the parameters are the IPC contract.
pub fn import_agent_memory<R: Runtime>(
    owner: String,
    scope: Scope,
    path: String,
    digest: String,
    selected: Vec<Chosen>,
    app: AppHandle<R>,
    project: Scoped<'_, ProjectState>,
) -> Result<Imports, String> {
    let started = Instant::now();
    let run = || {
        let memory = memory(&app, &project, &owner, Some(scope))?;
        let bundle =
            read_bundle(Path::new(&path), &crate::notes::now_rfc3339()).map_err(refusal)?;
        if bundle.digest != digest {
            return Err(refusal(BundleError::Changed));
        }
        stop_dream(&app);
        let done = memory
            .import(scope, &incoming(&bundle), &selected, present_person(&app))
            .map_err(|error| error.code().to_string())?;
        emit_changed(&app, memory.owner(), scope, None);
        Ok(done)
    };
    logged(&app, "import", started, run(), |done| done.added + done.updated)
}

/// OKF-FR-MZKB.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn undo_agent_memory_import<R: Runtime>(
    owner: String,
    scope: Scope,
    import_id: String,
    app: AppHandle<R>,
    project: Scoped<'_, ProjectState>,
) -> Result<Undone, String> {
    let started = Instant::now();
    let run = || {
        let memory = memory(&app, &project, &owner, Some(scope))?;
        stop_dream(&app);
        let done = memory
            .undo_import(&import_id, present_person(&app))
            .map_err(|error| error.code().to_string())?;
        emit_changed(&app, memory.owner(), scope, None);
        Ok(done)
    };
    logged(&app, "undo_import", started, run(), |done| done.undone)
}
