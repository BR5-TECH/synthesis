//! What a tab shows of the proof of a draft or of an OpenSpec change
//! (`POD-proof-of-delivery.md` POD-FR-COMT, POD-FR-JGGH, POD-FR-REEG).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::*;
use crate::drafts::proof::{StoredProofRecord, PROOF_PAGE_FILE, PROOF_RECORD_FILE};

/// The state of the proof that a tab shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProofStatusState {
    #[default]
    None,
    Making,
    Saved,
    Missing,
    /// POD-FR-REEG: the fetched branch of the remote holds it.
    NotHere,
}

/// POD contract surface `ProofStatus`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProofStatus {
    pub state: ProofStatusState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft_id: Option<String>,
    /// The run of the stored proof, where the draft holds one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    /// Missing alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// POD-FR-COMT: the state of the proof of the draft `draft_id`.
pub fn draft_status<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    draft_id: &str,
) -> Result<ProofStatus, String> {
    let root = root_of(app)?;
    let queue = crate::graduation::queue::project_queue(app);
    let runs: Vec<&GraduationRun> = queue
        .iter()
        .flat_map(|queue| queue.runs.iter())
        .filter(|run| run.proof.draft_id.as_deref() == Some(draft_id))
        .collect();
    let stored = crate::drafts::proof::read_stored_proof_record(&root, draft_id);
    let status = settle(app, &runs, stored.as_ref(), || remote_holds(&root, draft_id));
    Ok(with_draft(status, draft_id))
}

/// POD-FR-JGGH: the state of the proof of the OpenSpec change `change`, as the
/// tab of that change on `stream_id` shows it.
pub fn change_status<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    stream_id: Option<&str>,
    change: &str,
) -> Result<ProofStatus, String> {
    let root = root_of(app)?;
    let queue = crate::graduation::queue::project_queue(app);
    let mut runs: Vec<&GraduationRun> = queue
        .iter()
        .flat_map(|queue| queue.runs.iter())
        .filter(|run| run.proof.draft_id.is_some())
        .filter(|run| {
            let runs = queue.as_ref().map_or(&[][..], |queue| &queue.runs);
            change_among(runs, run).as_deref() == Some(change)
        })
        .collect();
    let on_stream = |run: &&GraduationRun| Some(run.stream_id.as_str()) == stream_id;
    if runs.iter().any(on_stream) {
        runs.retain(on_stream);
    }
    let names = |record: &StoredProofRecord| record.change.as_deref() == Some(change);
    // The fetched branches are walked one time at most for each read.
    let fetched = std::cell::OnceCell::new();
    let fetched = || fetched.get_or_init(|| remote_proofs(&root));
    let draft_id = runs
        .iter()
        .max_by(|a, b| a.created_at.cmp(&b.created_at))
        .and_then(|run| run.proof.draft_id.clone())
        .or_else(|| newest(crate::drafts::proof::find_stored_proofs(&root), &names))
        .or_else(|| newest(fetched().clone(), &names));
    let Some(draft_id) = draft_id else {
        return Ok(ProofStatus::default());
    };
    runs.retain(|run| run.proof.draft_id.as_deref() == Some(draft_id.as_str()));
    let stored = crate::drafts::proof::read_stored_proof_record(&root, &draft_id).filter(&names);
    let status = settle(app, &runs, stored.as_ref(), || {
        fetched().iter().any(|(id, record)| *id == draft_id && names(record))
    });
    Ok(with_draft(status, &draft_id))
}

fn root_of<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Result<crate::fs::RootFs, String> {
    crate::factory::settings::project_root(app).map_err(|_| ERR_NO_PROJECT_OPEN.to_string())
}

/// POD-FR-REEG: whether the fetched branch of a remote holds the proof of
/// `draft_id`.
pub(crate) fn remote_holds(root: &crate::fs::RootFs, draft_id: &str) -> bool {
    remote_proofs(root).iter().any(|(id, _)| id == draft_id)
}

/// The draft of the newest proof that `keep` takes.
fn newest(
    proofs: Vec<(String, StoredProofRecord)>,
    keep: &impl Fn(&StoredProofRecord) -> bool,
) -> Option<String> {
    proofs
        .into_iter()
        .filter(|(_, record)| keep(record))
        .max_by(|a, b| a.1.saved_at.cmp(&b.1.saved_at))
        .map(|(id, _)| id)
}

/// Every state but `none` names its draft.
fn with_draft(mut status: ProofStatus, draft_id: &str) -> ProofStatus {
    if status.state != ProofStatusState::None {
        status.draft_id = Some(draft_id.to_string());
    }
    status
}

/// POD-FR-COMT: the first rule that holds decides the state: `making`,
/// `saved`, `not_here`, `missing`, else `none`.
fn settle<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    runs: &[&GraduationRun],
    stored: Option<&StoredProofRecord>,
    remote: impl FnOnce() -> bool,
) -> ProofStatus {
    let mut status = ProofStatus {
        run_id: stored.map(|record| record.run_id.clone()),
        ..ProofStatus::default()
    };
    if runs.iter().any(|run| is_making(app, run)) {
        status.state = ProofStatusState::Making;
    } else if stored.is_some() {
        status.state = ProofStatusState::Saved;
    } else if remote() {
        status.state = ProofStatusState::NotHere;
    } else {
        let ended = runs
            .iter()
            .filter(|run| matches!(run.proof.state, ProofState::Saved | ProofState::Missing))
            .max_by(|a, b| a.created_at.cmp(&b.created_at));
        if let Some(run) = ended.filter(|run| run.proof.state == ProofState::Missing) {
            status.state = ProofStatusState::Missing;
            status.error = run.proof.error.clone();
        }
    }
    status
}

/// Whether the proof step of `run` runs now: in the loop of a `proving` run, or
/// in a restart that holds its claim.
fn is_making<R: tauri::Runtime>(app: &tauri::AppHandle<R>, run: &GraduationRun) -> bool {
    if !matches!(run.proof.state, ProofState::Pending | ProofState::Running) {
        return false;
    }
    match run.state {
        GraduationRunState::Proving => true,
        state if state.work_is_done() => app
            .try_project_store::<GraduationState>()
            .is_some_and(|state| state.is_looping(&run.id)),
        _ => false,
    }
}

/// The most folders that the walk of a tree of the remote descends.
const MAX_DEPTH: usize = 64;

/// POD-FR-REEG: the proofs that the fetched `synthesis` branch of each remote
/// holds. A project with no such branch holds none.
fn remote_proofs(root: &crate::fs::RootFs) -> Vec<(String, StoredProofRecord)> {
    let mut found = Vec::new();
    let store: PathBuf = root.synthesis_root().path().to_path_buf();
    let Ok(repo) = git2::Repository::discover(&store) else { return found };
    // SBS-FR-PCHW: a co-located project keeps its offset in the branch.
    let offset = offset_of(&repo, &store);
    let pattern = format!("refs/remotes/*/{}", crate::synthesis_store::BRANCH);
    let Ok(references) = repo.references_glob(&pattern) else { return found };
    for reference in references.flatten() {
        let Ok(tree) = reference.peel_to_tree() else { continue };
        let drafts = offset.join(crate::storage_floor::DRAFTS_REL);
        let Ok(entry) = tree.get_path(&drafts) else { continue };
        let Ok(folder) = repo.find_tree(entry.id()) else { continue };
        walk(&repo, &folder, 0, &mut found);
    }
    found
}

/// The path of the store root below the working folder of its repository.
fn offset_of(repo: &git2::Repository, store: &Path) -> PathBuf {
    let inside = crate::changes::canonicalize_lenient;
    repo.workdir()
        .and_then(|workdir| inside(store).strip_prefix(inside(workdir)).ok().map(PathBuf::from))
        .unwrap_or_default()
}

fn walk(
    repo: &git2::Repository,
    folder: &git2::Tree<'_>,
    depth: usize,
    found: &mut Vec<(String, StoredProofRecord)>,
) {
    for entry in folder.iter() {
        if depth >= MAX_DEPTH || entry.kind() != Some(git2::ObjectType::Tree) {
            continue;
        }
        let (Ok(name), Ok(tree)) = (entry.name(), repo.find_tree(entry.id())) else { continue };
        let held = tree
            .get_name(PROOF_PAGE_FILE)
            .and_then(|_| tree.get_name(PROOF_RECORD_FILE))
            .map(|record| record.id());
        if let Some(record) = held {
            let record = repo
                .find_blob(record)
                .ok()
                .and_then(|blob| toml::from_str(std::str::from_utf8(blob.content()).ok()?).ok());
            match record {
                Some(record) => found.push((name.to_string(), record)),
                None => logging::log_warn(
                    &crate::logging::Unpublished,
                    &BUFFER,
                    &[Domain::Backend],
                    "fetched proof record could not be read",
                    log_fields! { "draft_id" => name.to_string() },
                ),
            }
        } else if tree.get_name(crate::drafts::RECORD_FILE).is_none() {
            // A folder of drafts. The folders of one draft hold no proof.
            walk(repo, &tree, depth + 1, found);
        }
    }
}
