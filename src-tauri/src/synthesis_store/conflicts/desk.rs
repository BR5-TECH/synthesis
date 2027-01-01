//! What the window and the agent do with the conflicts of the open project
//! (`CFR-synthesis-conflicts.md`): list them, decide, undo, and close.

use std::collections::BTreeSet;

use git2::Repository;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::arrive::{refresh, Mark};
use super::disk::{same, Disk};
use super::ledger::{is_in, kinds_of, Book, Conflict, Decided, Ledger, Notice, Use};
use super::pieces::PieceKind;
use super::tree::{Join, UnitKind};
use crate::factory::hld::store::HldStore;
use crate::log_fields;
use crate::logging::{self, Domain};
use crate::notes::timestamps::now_rfc3339;
use crate::project::OpenProject as _;
use crate::project_scope::events::EmitToProject as _;
use crate::project_scope::ProjectStores as _;
use crate::synthesis_store::state::SynthesisState;
use crate::synthesis_store::{mount, repo, shares};

/// CFR-FR-NZAS: the list of the project changed.
pub const CHANGED: &str = "synthesis-conflicts-changed";

/// The project has no `synthesis` branch.
pub const ERR_NO_STORE: &str = "synthesis_store_unavailable";
/// No open conflict has the id.
pub const ERR_UNKNOWN: &str = "conflict_not_found";

/// One item of the plan, for the names and the places that a view shows.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanEntry {
    pub id: String,
    pub kind: Value,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub due: Option<String>,
}

/// The list as the window reads it.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictList {
    pub conflicts: Vec<Conflict>,
    pub notices: Vec<Notice>,
    pub joined: usize,
    /// The items of the plan, where a conflict is about the plan.
    pub plan: Vec<PlanEntry>,
}

/// One answer of the author.
#[derive(Clone, Debug, Deserialize)]
pub struct Decision {
    pub id: String,
    #[serde(rename = "use")]
    pub answer: Use,
    #[serde(default)]
    pub text: Option<String>,
    /// CFR-FR-IERM: the value in use that the author saw.
    #[serde(default)]
    pub seen: Option<Value>,
}

/// A decision that was not written, and why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Refused {
    pub id: String,
    pub reason: String,
}

/// What a call did.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Outcome {
    pub list: ConflictList,
    pub renewed: Vec<String>,
    pub refused: Vec<Refused>,
}

/// What the commit of the decisions needs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Written {
    pub tasks: Vec<String>,
    pub any: bool,
}

/// The conflicts of one project: its ledger, its hidden worktree, and its folder.
pub struct Desk {
    pub book: Book,
    pub repo: Repository,
    pub offset: String,
}

impl Desk {
    /// The desk of the open project.
    pub fn open<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Result<Desk, String> {
        let project = app.open_project_state().ok_or("no project open")?;
        let offset = project.root_offset();
        // The store root is the folder of the project in the hidden worktree.
        let root = project.store_root().ok_or(ERR_NO_STORE)?;
        let dir = root.ancestors().nth(offset.components().count()).ok_or(ERR_NO_STORE)?;
        let repo = repo::open_store(dir).map_err(|_| ERR_NO_STORE)?;
        let book = Book::new(project.require_store().ok());
        Ok(Desk { book, repo, offset: mount::offset_text(&offset) })
    }

    fn disk(&self) -> Result<Disk<'_>, String> {
        let root = self.repo.workdir().ok_or(ERR_NO_STORE)?;
        Ok(Disk { repo: &self.repo, root: self.book.reach(root)? })
    }

    fn view(&self, disk: &Disk<'_>, ledger: &Ledger) -> ConflictList {
        let is_shown = |c: &&Conflict| !c.settling && c.is_in(&self.offset);
        let mut conflicts: Vec<Conflict> =
            ledger.conflicts.iter().filter(is_shown).cloned().collect();
        for conflict in conflicts.iter_mut().filter(|c| c.is_open() && c.shared) {
            conflict.held = is_held(disk, conflict);
        }
        let plan = match conflicts.iter().find(|c| c.unit.kind == UnitKind::Plan) {
            Some(conflict) => plan_entries(disk, &conflict.unit.path),
            None => Vec::new(),
        };
        let notices = ledger.notices.iter().filter(|n| is_in(&n.unit.path, &self.offset));
        let notices = notices.cloned().collect();
        ConflictList { conflicts, notices, joined: ledger.joined, plan }
    }

    /// The list, brought to the files as they are now (CFR-FR-HJGR).
    pub fn list(&self) -> Result<ConflictList, String> {
        let disk = self.disk()?;
        self.book.change(|ledger| {
            refresh(&disk, ledger, None);
            Ok(self.view(&disk, ledger))
        })
    }

    /// CFR-FR-QECI, CFR-FR-IERM, CFR-FR-UMFR: write the answers of the author.
    pub fn decide(&self, decisions: Vec<Decision>) -> Result<(Outcome, Written), String> {
        let _sequence = crate::git::write_guard::off_main::in_sequence();
        let disk = self.disk()?;
        self.book
            .change(|ledger| {
                let (mut outcome, mut written) = (Outcome::default(), Written::default());
                // Before the first answer changes a file.
                let asked = |c: &&Conflict| decisions.iter().any(|decision| decision.id == c.id);
                let held: BTreeSet<String> = ledger
                    .conflicts
                    .iter()
                    .filter(asked)
                    .filter(|conflict| is_held(&disk, conflict))
                    .filter_map(|conflict| conflict.unit.id.clone())
                    .collect();
                for decision in decisions {
                    let id = decision.id.clone();
                    let conflict =
                        ledger.find(&id).filter(|c| c.is_open() && c.is_in(&self.offset));
                    let result = match conflict {
                        Some(conflict) => {
                            let is_held =
                                conflict.unit.id.as_ref().is_some_and(|id| held.contains(id));
                            decide_one(&disk, conflict, decision, is_held)
                        }
                        None => Err(ERR_UNKNOWN.to_string()),
                    };
                    match result {
                        Ok(Some(done)) => {
                            written.any |= done.any;
                            written.tasks.extend(done.tasks);
                        }
                        Ok(None) => outcome.renewed.push(id),
                        Err(reason) => outcome.refused.push(Refused { id, reason }),
                    }
                }
                outcome.list = self.view(&disk, ledger);
                Ok((outcome, written))
            })
            .map(|(outcome, written)| (outcome, self.commit(written)))
    }

    /// CFR-FR-SEBT: commit what an answer wrote before anybody can write more into its
    /// task. The background thread pushes it.
    fn commit(&self, mut written: Written) -> Written {
        let mut tasks = shares::Shares::default();
        written.tasks.iter().for_each(|id| tasks.add(id.clone()));
        if !written.any {
            return written;
        }
        let is_done = shares::commit_shared(&self.repo, &tasks).is_ok();
        // Nobody shares the task later, because the author can type in it before that. A
        // task whose commit failed is held then, and the top bar says so.
        written.tasks.drain(..).for_each(|id| shares::forget_share(&id));
        if is_done {
            return written;
        }
        logging::log_warn(
            &logging::Unpublished,
            &logging::BUFFER,
            &[Domain::Backend],
            "an answer about a conflict was written and is not committed yet",
            log_fields! {},
        );
        written
    }

    /// CFR-FR-YCUT: put back what a decision replaced.
    pub fn undo(&self, id: &str) -> Result<(Outcome, Written), String> {
        let _sequence = crate::git::write_guard::off_main::in_sequence();
        let disk = self.disk()?;
        self.book
            .change(|ledger| {
                let (mut outcome, mut written) = (Outcome::default(), Written::default());
                let offset = &self.offset;
                let conflict = ledger.find(id).filter(|c| !c.is_open() && c.is_in(offset));
                let conflict = conflict.ok_or(ERR_UNKNOWN)?;
                let is_held = is_held(&disk, conflict);
                let (piece, now) = disk.now(conflict);
                let decided = conflict.decision.clone().ok_or(ERR_UNKNOWN)?;
                if !same(now.as_ref(), decided.value.as_ref()) {
                    conflict.in_use.value = now;
                    conflict.in_use.at = now_rfc3339();
                    conflict.piece = piece;
                    outcome.renewed.push(id.to_string());
                } else if decided.answer != Use::InUse {
                    conflict.piece =
                        disk.write(conflict, &piece, conflict.in_use.value.as_ref())?;
                    if let Some(mark) = Mark::of(conflict) {
                        shares::forget_mark(&self.repo, &mark);
                    }
                    written = written_of(&disk, conflict, false, is_held);
                } else {
                    conflict.piece = piece;
                }
                conflict.decision = None;
                outcome.list = self.view(&disk, ledger);
                Ok((outcome, written))
            })
            .map(|(outcome, written)| (outcome, self.commit(written)))
    }

    /// CFR-FR-CNKG: remove what is done.
    pub fn close(&self) -> Result<ConflictList, String> {
        let disk = self.disk()?;
        self.book.change(|ledger| {
            let done = ledger.conflicts.iter().filter(|c| !c.is_open() && c.is_in(&self.offset));
            done.for_each(|conflict| super::arrive::let_go(&self.repo, conflict));
            ledger.conflicts.retain(|c| c.is_open() || !c.is_in(&self.offset));
            ledger.notices.retain(|notice| !is_in(&notice.unit.path, &self.offset));
            Ok(self.view(&disk, ledger))
        })
    }
}

/// `None` is a conflict whose value in use is another one than the author saw.
fn decide_one(
    disk: &Disk<'_>,
    conflict: &mut Conflict,
    decision: Decision,
    is_held: bool,
) -> Result<Option<Written>, String> {
    let (piece, now) = disk.now(conflict);
    let is_link = conflict.piece.kind == PieceKind::Links;
    if !is_link && !same(now.as_ref(), decision.seen.as_ref()) {
        conflict.in_use.value = now;
        conflict.in_use.at = now_rfc3339();
        conflict.piece = piece;
        return Ok(None);
    }
    let value = match decision.answer {
        Use::InUse => now,
        Use::Waiting => conflict.waiting.value.clone(),
        Use::Text => Some(typed(decision.text.as_deref(), conflict)?),
    };
    // CFR-FR-GLLW: nothing goes into the text of a task that is implemented.
    if conflict.piece.kind == PieceKind::Edits && decision.answer != Use::InUse {
        return Err(super::disk::ERR_INVALID.to_string());
    }
    if decision.answer != Use::InUse {
        check_file(disk, conflict, value.as_ref())?;
    }
    let mut written = Written::default();
    let mut stands = piece;
    if decision.answer != Use::InUse {
        // An undo needs the version that goes, also where no commit has it.
        super::arrive::keep(disk.repo, conflict.in_use.value.as_ref(), true);
        // A join can commit the file at once, so the mark comes first.
        let is_new = !conflict.unit.id.as_deref().is_some_and(shares::is_sharing);
        written = written_of(disk, conflict, true, is_held);
        stands = disk.write(conflict, &stands, value.as_ref()).inspect_err(|_| {
            // CFR-FR-SEBT: a later edit of the task is not shared by an answer that failed.
            written.tasks.iter().filter(|_| is_new).for_each(|id| shares::forget_share(id));
            if let Some(mark) = Mark::of(conflict) {
                shares::forget_mark(disk.repo, &mark);
            }
        })?;
    }
    conflict.decision = Some(Decided {
        answer: decision.answer,
        text: decision.text,
        at: now_rfc3339(),
        value,
        piece: stands.clone(),
    });
    // A text can change on its way to the file, for example its last line end.
    let on_disk = disk.now(conflict).1;
    if let (Some(decided), false) = (conflict.decision.as_mut(), is_link) {
        decided.value = on_disk;
    }
    Ok(Some(written))
}

/// Whether the task of a conflict has edits that are not shared.
fn is_held(disk: &Disk<'_>, conflict: &Conflict) -> bool {
    let id = conflict.unit.id.as_deref().filter(|_| conflict.unit.kind == UnitKind::Task);
    id.is_some_and(|id| {
        !shares::is_sharing(id) && super::arrive::is_held(disk, id, &conflict.unit.path)
    })
}

/// CFR-FR-SEBT: a task that is not shared stays so, also where only another part of it has
/// edits of the author.
fn written_of(disk: &Disk<'_>, conflict: &Conflict, mark: bool, is_held: bool) -> Written {
    if !conflict.shared || is_held {
        return Written::default();
    }
    let id = conflict.unit.id.clone().filter(|_| conflict.unit.kind == UnitKind::Task);
    let mark = Mark::of(conflict).filter(|_| mark);
    shares::begin_share(disk.repo, id.as_deref(), mark.as_ref());
    Written { tasks: id.into_iter().collect(), any: true }
}

/// CFR-FR-UMFR: a whole file that the author selects is one that the application can read.
fn check_file(disk: &Disk<'_>, conflict: &Conflict, value: Option<&Value>) -> Result<(), String> {
    if conflict.piece.kind != PieceKind::File {
        return Ok(());
    }
    let Some(value) = value else { return Ok(()) };
    let bytes = disk.blob(value).ok_or(super::disk::ERR_WRITE)?;
    let is_record = conflict.piece.key.first().is_some_and(|rel| rel == crate::tasks::RECORD_FILE);
    let is_valid = match (super::tree::rule_of(&conflict.unit.path).1, String::from_utf8(bytes)) {
        (Join::Plan, Ok(text)) => crate::flow_validation::model::parse_valid(&text).is_ok(),
        (Join::Record, Ok(text)) => text.parse::<toml_edit::DocumentMut>().is_ok(),
        (Join::Hld, Ok(text)) => serde_json::from_str::<HldStore>(&text).is_ok(),
        (_, Ok(text)) if is_record => text.parse::<toml_edit::DocumentMut>().is_ok(),
        (Join::Plan | Join::Record | Join::Hld, Err(_)) => false,
        _ => !is_record,
    };
    is_valid.then_some(()).ok_or(super::disk::ERR_INVALID.to_string())
}

/// The keys whose value is a word of the author. Each other word is one of a list that
/// the application knows, so nobody types it.
const OWN_WORDS: &[&str] = &["name", "nickname", "title", "release", "due"];

/// CFP-FR-SQJW, CFR-FR-UMFR: a value that the author typed, in the type of the two
/// versions.
pub fn typed(text: Option<&str>, conflict: &Conflict) -> Result<Value, String> {
    let refused = || super::disk::ERR_INVALID.to_string();
    let text = text.ok_or_else(refused)?;
    if conflict.piece.kind == PieceKind::Text {
        return Ok(Value::from(text));
    }
    if conflict.piece.kind != PieceKind::Value {
        return Err(refused());
    }
    let values = [&conflict.in_use.value, &conflict.waiting.value];
    if values.iter().any(|value| value.as_ref().is_some_and(Value::is_number)) {
        let number: Value = serde_json::from_str(text.trim()).map_err(|_| refused())?;
        let is_usable = number.as_i64().is_some_and(|number| {
            let key = &conflict.piece.key;
            match conflict.unit.kind {
                UnitKind::Agent => crate::agents::accepts_number(key, number),
                _ => crate::project_settings::accepts_number(key, number),
            }
        });
        return is_usable.then_some(number).ok_or_else(refused);
    }
    let is_own = conflict.piece.key.last().is_some_and(|key| OWN_WORDS.contains(&key.as_str()));
    let text = text.trim();
    (is_own && !text.is_empty() && !text.contains('\n'))
        .then(|| Value::from(text))
        .ok_or_else(refused)
}

fn plan_entries(disk: &Disk<'_>, path: &str) -> Vec<PlanEntry> {
    let text = disk.root.read_text(path).unwrap_or_default();
    let Ok(plan) = crate::flow_validation::model::parse_valid(&text) else { return Vec::new() };
    let entry = |item: crate::flow_validation::model::Item| PlanEntry {
        id: item.id,
        kind: serde_json::to_value(item.kind).unwrap_or_default(),
        name: item.name,
        parent_id: item.parent_id,
        due: item.due,
    };
    plan.items.into_iter().map(entry).collect()
}

// ---- The open project ------------------------------------------------------------

#[derive(Clone, Serialize)]
struct Changed {
    open: usize,
}

/// A save of the open plan made conflicts. The pass that commits the save finds them as
/// new ones and starts the one turn of the agent (CFR-FR-CKAE).
pub fn on_saved<R: tauri::Runtime>(app: &tauri::AppHandle<R>, new: usize) {
    if new > 0 {
        announce_now(app);
    }
}

/// Tell the window and the status about the list.
fn announce<R: tauri::Runtime>(app: &tauri::AppHandle<R>, list: &ConflictList) {
    let open = list.conflicts.iter().filter(|conflict| conflict.is_open()).count();
    let state = app.project_store::<SynthesisState>();
    let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    state.set(app, |status| {
        status.sync.conflicts = count(open);
        status.sync.notices = count(list.notices.len());
    });
    let _ = app.emit_project(CHANGED, Changed { open });
    // DIB-FR-YWOK: the pass emits the change of the decision inbox.
    crate::factory::orchestrator::recompute::schedule(app);
}

/// The agent suggested answers.
pub fn announce_now<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    if let Ok(list) = Desk::open(app).and_then(|desk| desk.list()) {
        announce(app, &list);
    }
}

/// CFR-FR-NZAS, CFR-FR-CKAE: the background thread found another list. `new` counts the
/// conflicts that a join brought.
pub fn on_join<R: tauri::Runtime>(app: &tauri::AppHandle<R>, new: usize) {
    if let Ok(list) = Desk::open(app).and_then(|desk| desk.list()) {
        announce(app, &list);
    }
    if new > 0 {
        super::agent::wake(app, new);
    }
}

/// CFR-FR-FZVO: the watchers of the branch folder report the files that the call wrote.
fn finish<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    act: &str,
    ids: &[String],
    (outcome, written): (Outcome, Written),
) -> Outcome {
    let state = app.project_store::<SynthesisState>();
    if let Some(worker) = state.worker().filter(|_| written.any) {
        worker.decided();
    }
    announce(app, &outcome.list);
    logging::log_info(
        app,
        &logging::BUFFER,
        &[Domain::Backend],
        "conflicts of the synthesis branch were answered",
        log_fields! {
            "act" => act.to_string(),
            "count" => ids.len(),
            "kinds" => kinds_of(outcome.list.conflicts.iter().filter(|c| ids.contains(&c.id))),
            "renewed" => outcome.renewed.len(),
            "refused" => outcome.refused.len(),
        },
    );
    outcome
}

/// The conflicts and the notices of the project.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn list_synthesis_conflicts<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
) -> Result<ConflictList, String> {
    match Desk::open(&app) {
        Ok(desk) => desk.list(),
        // A project with no branch has nothing that waits.
        Err(reason) if reason == ERR_NO_STORE => Ok(ConflictList::default()),
        Err(reason) => Err(reason),
    }
}

/// Write the answers of the author, and share them.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn decide_synthesis_conflicts<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    decisions: Vec<Decision>,
) -> Result<Outcome, String> {
    let ids: Vec<String> = decisions.iter().map(|decision| decision.id.clone()).collect();
    let done = Desk::open(&app)?.decide(decisions)?;
    Ok(finish(&app, "decide", &ids, done))
}

/// Put back what one decision replaced.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn undo_synthesis_conflict<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    id: String,
) -> Result<Outcome, String> {
    let done = Desk::open(&app)?.undo(&id)?;
    Ok(finish(&app, "undo", &[id], done))
}

/// Remove the decided conflicts and the notices.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn close_synthesis_conflicts<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
) -> Result<ConflictList, String> {
    let list = Desk::open(&app)?.close()?;
    announce(&app, &list);
    Ok(list)
}

/// One image of a conflict as a data URL. `side` is `before`, `in_use`, or `waiting`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn read_synthesis_conflict_image<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    id: String,
    side: String,
) -> Result<String, String> {
    use base64::Engine as _;
    let desk = Desk::open(&app)?;
    let mut ledger = desk.book.read()?;
    let conflict = ledger.find(&id).filter(|c| c.is_in(&desk.offset)).ok_or(ERR_UNKNOWN)?;
    let value = match side.as_str() {
        "before" => conflict.before.as_ref(),
        "in_use" => conflict.in_use.value.as_ref(),
        _ => conflict.waiting.value.as_ref(),
    };
    let bytes = value.and_then(|value| desk.disk().ok()?.blob(value)).ok_or(ERR_UNKNOWN)?;
    let name = conflict.piece.key.first().map(String::as_str).unwrap_or_default();
    let kind = match name.rsplit('.').next().unwrap_or_default().to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => "jpeg",
        "gif" => "gif",
        "webp" => "webp",
        "svg" => "svg+xml",
        "avif" => "avif",
        "bmp" => "bmp",
        _ => "png",
    };
    let data = base64::engine::general_purpose::STANDARD.encode(bytes);
    Ok(format!("data:image/{kind};base64,{data}"))
}

#[cfg(test)]
mod tests;
