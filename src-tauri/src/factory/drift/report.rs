//! DRF-FR-CKDX to DRF-FR-SZBL: a check of the area `design`. The default agent compares
//! the HLD and the features with the specifications in its own turn, and reports what it
//! found step by step. The rules for a difference are those of the area `built`.

use std::collections::BTreeSet;

use serde_json::Value;
use tauri::{AppHandle, Runtime};

use super::answers::{check_difference, known_as, AgentDifference, Known};
use super::input::{earlier, features, read_plan, EarlierEntry, PlanNow};
use super::model::{
    Area, Cause, CheckState, DesignTurn, Difference, DriftCheckSummary, DriftFile, EndReason, Kind,
    NotChecked, Part, PartState, StoredCheck, MAX_REQUEST,
};
use super::plan_items::PlanItems;
use super::planning::PlanTurns;
use super::progress::Added;
use super::run_side::{proved, runs_of};
use super::sources::{hld_texts, Sources};
use super::text::same_text;
use super::{emit_changed, load, load_home, unknown_check, update, ERR_REQUEST_INVALID};
use crate::agent_conversations::AgentTurn;
use crate::comments::DiscussionTarget;
use crate::conversation::answering::{write_request, DECIDED_LEAD};
use crate::factory::orchestrator::oplog::Op;
use crate::factory::orchestrator::store::{home, FactoryHome};
use crate::factory::settings::project_root;
use crate::factory::FactoryError;
use crate::logging::{LogBuffer, BUFFER};
use crate::project::OpenProject as _;

/// DRF-FR-AUSK: how many differences one call takes.
pub const MAX_REPORTED: usize = 20;

/// Who reports: the agent of one turn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reporter {
    pub discussion_id: String,
    pub agent_id: String,
}

/// One part as the agent reports it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReportedPart {
    pub title: String,
    pub features: Vec<String>,
    pub specifications: Vec<String>,
    pub state: PartState,
    pub why: Option<String>,
}

/// DRF-FR-CKDX: the arguments of `report_drift_check`.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub check_id: Option<String>,
    pub request: Option<String>,
    pub parts: Vec<ReportedPart>,
    /// Each one is read alone, so that one with a wrong shape loses no other.
    pub differences: Vec<Value>,
    pub planned: usize,
    pub ended: bool,
}

/// DRF-FR-AUSK: one difference that was not stored.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Refused {
    /// Its position in the call.
    pub index: usize,
    pub problems: Vec<String>,
}

/// What one call did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reported {
    pub check: DriftCheckSummary,
    /// Whether this is the first call of its turn for this check.
    pub first: bool,
    pub stored: usize,
    /// The differences that were known already.
    pub known: usize,
    pub refused: Vec<Refused>,
    /// The names of the parts that the project does not have. The part stands without them.
    pub unknown: Vec<String>,
}

/// The project as the default agent reads it.
struct Project {
    sources: Sources,
    features: BTreeSet<String>,
    specifications: BTreeSet<String>,
    plan: PlanNow,
}

impl Project {
    fn read<R: Runtime>(app: &AppHandle<R>) -> Result<Self, FactoryError> {
        let root = project_root(app)?;
        let failed = |_| FactoryError::state_unavailable();
        let repo = crate::changes::open_repo(root.path()).map_err(failed)?;
        // A project with no commit has no history, so nothing proves a decision in it.
        let head = repo.head().and_then(|head| head.peel_to_commit()).map(|commit| commit.id());
        let commit = head.unwrap_or(git2::Oid::ZERO_SHA1);
        let offset = app.open_project_state().map(|state| state.root_offset()).unwrap_or_default();
        let sources =
            Sources::new(repo, commit, &offset, hld_texts(&root)?).in_worktree(root.clone());
        let features = features(&sources).into_iter().map(|feature| feature.id).collect();
        let links = crate::factory::hld::specs::list_specification_links(app, &root);
        let specifications = links.into_iter().map(|link| link.path).collect();
        Ok(Self { sources, features, specifications, plan: read_plan(app) })
    }

    fn known(&self) -> Known<'_> {
        let plan: Option<&PlanItems> = self.plan.items.as_ref();
        let (sources, features) = (&self.sources, &self.features);
        let specifications = &self.specifications;
        Known { area: Area::Design, sources, features, specifications, plan }
    }

    /// DRF-FR-WIDF: the differences of all checks that are not settled.
    fn earlier(&self, file: &DriftFile) -> Vec<EarlierEntry> {
        earlier(file, &self.sources, self.plan.items.as_ref(), self.plan.proposal_waits)
    }

    /// The part as the check keeps it, with the names that the project has. The others go
    /// into `unknown`.
    fn part(&self, given: ReportedPart, unknown: &mut Vec<String>) -> Part {
        let mut keep = |names: Vec<String>, found: &dyn Fn(&str) -> Option<String>| {
            let mut out: Vec<String> = Vec::new();
            for name in names {
                match found(&name) {
                    Some(name) if !out.contains(&name) => out.push(name),
                    Some(_) => {}
                    None => unknown.push(name),
                }
            }
            out
        };
        let specification = |path: &str| {
            let path = self.sources.project_path(path)?;
            (self.sources.text(&path).is_some() && !self.sources.is_hld(&path)).then_some(path)
        };
        let feature = |id: &str| {
            let of_plan = || self.plan.items.as_ref()?.find(id).map(|(id, _)| id.to_string());
            let id = id.trim();
            self.features.get(id).cloned().or_else(of_plan)
        };
        Part {
            title: given.title.trim().to_string(),
            feature_ids: keep(given.features, &feature),
            specifications: keep(given.specifications, &specification),
            state: given.state,
            // `cause` holds the code of a run, and the words of an agent are no code.
            not_checked: given
                .why
                .filter(|why| given.state != PartState::Checked && !why.trim().is_empty())
                .map(|why| NotChecked {
                    what: match given.state {
                        PartState::PartlyChecked => "The rest of the part".into(),
                        _ => "The full part".into(),
                    },
                    why,
                })
                .into_iter()
                .collect(),
            ..Part::default()
        }
    }
}

/// DRF-FR-WIDF: the differences of all checks that are not settled, for the default agent
/// before it compares.
pub fn known_now<R: Runtime>(app: &AppHandle<R>) -> Result<Vec<EarlierEntry>, FactoryError> {
    let (_, file) = load_home(app)?;
    if file.checks.is_empty() {
        return Ok(Vec::new());
    }
    Ok(Project::read(app)?.earlier(&file))
}

/// DRF-FR-CKDX: the parts of one call. A part with the title of one that the check has is
/// that part.
fn take_parts(check: &mut StoredCheck, parts: Vec<Part>) {
    for part in parts {
        match check.parts.iter_mut().find(|held| same_text(&held.title, &part.title)) {
            Some(held) => *held = part,
            None => check.parts.push(part),
        }
    }
}

/// DRF-FR-CKDX, DRF-FR-QEZN: the check ends.
fn close(check: &mut StoredCheck, by_agent: bool) {
    let waits = check.parts.iter().any(|part| part.state == PartState::Waiting);
    let more = check.parts.iter().any(|part| part.state != PartState::Checked);
    check.end = Some(match by_agent {
        true if check.room() == 0 && more => EndReason::PageFull,
        true if !waits => EndReason::AllChecked,
        _ => EndReason::TurnEnd,
    });
    check.ended_at = Some(crate::notes::now_rfc3339());
}

/// DRF-FR-CKDX: the check that a call reports to: the one that it names, the one of this
/// turn, or a new one. An ended one is open again until the call or the turn ends it
/// (DRF-FR-EDXA).
fn check_for<'a>(
    file: &'a mut DriftFile,
    report: &Report,
    by: &Reporter,
) -> Result<(&'a mut StoredCheck, bool), FactoryError> {
    let now = crate::notes::now_rfc3339;
    // DRF-FR-SZBL: the turn that the author started for a check has reported nothing yet,
    // so it has no agent.
    let started =
        |turn: &DesignTurn| turn.agent_id.is_none() && turn.discussion_id == by.discussion_id;
    let mine = |turn: &DesignTurn| turn.agent_id.as_deref() == Some(&by.agent_id);
    let named = report.check_id.as_deref().map(str::trim).filter(|id| !id.is_empty());
    let of_turn = |is: &dyn Fn(&DesignTurn) -> bool| {
        file.checks.iter().find(|check| check.turn.as_ref().is_some_and(is))
    };
    let of_this_turn = || of_turn(&mine).or_else(|| of_turn(&started));
    let id = named.map(str::to_string).or_else(|| of_this_turn().map(|check| check.id.clone()));
    let id = match id {
        Some(id) => id,
        None => {
            let request = report.request.as_deref().unwrap_or_default().trim().to_string();
            if request.is_empty() || request.chars().count() > MAX_REQUEST {
                let message = "The first call needs a `request` of 1 to 4000 characters.";
                return Err(FactoryError::new(ERR_REQUEST_INVALID, message));
            }
            let check = StoredCheck::of_design(request, Cause::Agent);
            let id = check.id.clone();
            file.checks.push(check);
            id
        }
    };
    let check = file.check_mut(&id).filter(|check| check.area == Area::Design);
    let check = check.ok_or_else(unknown_check)?;
    let first = !check.turn.as_ref().is_some_and(mine);
    let turn = check.turn.get_or_insert_default();
    turn.discussion_id.clone_from(&by.discussion_id);
    turn.agent_id = Some(by.agent_id.clone());
    check.started_at.get_or_insert_with(now);
    (check.end, check.ended_at) = (None, None);
    Ok((check, first))
}

/// DRF-FR-AUSK: the difference that one entry of a call gives, or its problems. `Ok(None)`
/// is one that is known already, with its id in `known`.
fn read_one(
    given: &Value,
    project: &Known<'_>,
    earlier: &BTreeSet<String>,
    known: &mut BTreeSet<String>,
) -> Result<Option<AgentDifference>, Vec<String>> {
    let mut found: AgentDifference = serde_json::from_value(given.clone())
        .map_err(|e| vec![format!("it does not have the shape of a difference: {e}")])?;
    if let Some(id) = known_as(&mut found, earlier).map_err(|problem| vec![problem])? {
        known.insert(id);
        return Ok(None);
    }
    let problems = check_difference(&mut found, project);
    if problems.is_empty() {
        Ok(Some(found))
    } else {
        Err(problems)
    }
}

/// DRF-FR-CKDX: `report_drift_check(check_id, request, parts, differences, planned, ended)`
/// on the calling thread.
pub fn report_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    by: &Reporter,
    report: Report,
) -> Result<Reported, FactoryError> {
    let op = Op::start(app, buffer, "report_drift_check");
    let run = || {
        if report.parts.iter().any(|part| part.title.trim().is_empty()) {
            let message = "Each entry of `parts` needs a `title`.";
            return Err(FactoryError::new(ERR_REQUEST_INVALID, message));
        }
        let home = home(app)?;
        let project = Project::read(app)?;
        let earlier: Vec<EarlierEntry> = project.earlier(&load(&home)?);
        let ids: BTreeSet<String> = earlier.iter().map(|entry| entry.id.clone()).collect();
        let mut known: BTreeSet<String> = BTreeSet::new();
        let mut again = 0;
        let mut refused: Vec<Refused> = Vec::new();
        let mut good: Vec<(usize, Difference)> = Vec::new();
        let mut runs = runs_of(app);
        for (index, given) in report.differences.iter().enumerate() {
            if index >= MAX_REPORTED {
                let problems =
                    vec!["one call takes 20 differences: send it in the next one".into()];
                refused.push(Refused { index, problems });
                continue;
            }
            match read_one(given, &project.known(), &ids, &mut known) {
                Ok(Some(found)) => {
                    // DRF-FR-CRRV: the application looks for the decision itself.
                    let mut found = proved(found, &project.sources, &mut runs);
                    if found.kind == Kind::MissingWork {
                        let plan = project.plan.items.as_ref();
                        found.gap = plan.and_then(|plan| plan.gap_of(&found.sides));
                    }
                    good.push((index, found));
                }
                Ok(None) => again += 1,
                Err(problems) => refused.push(Refused { index, problems }),
            }
        }
        let mut unknown = Vec::new();
        let parts: Vec<Part> =
            report.parts.iter().map(|part| project.part(part.clone(), &mut unknown)).collect();
        let head = project.sources.head();
        let (check, first, stored) = update(&home, |file| {
            // An agent often sends the stored ones again beside the corrected ones.
            let open: Vec<(String, String)> = {
                let all = file.checks.iter().flat_map(|check| &check.differences);
                let mine = all.filter(|d| ids.contains(&d.id));
                mine.map(|d| (d.id.clone(), d.statement.clone())).collect()
            };
            let (check, first) = check_for(file, &report, by)?;
            check.commit.get_or_insert(head);
            take_parts(check, parts);
            let mut stored = 0;
            for (index, found) in good {
                if let Some((id, _)) = open.iter().find(|(_, s)| same_text(s, &found.statement)) {
                    known.insert(id.clone());
                    again += 1;
                    continue;
                }
                match check.add(found) {
                    Added::New => stored += 1,
                    Added::Joined => again += 1,
                    Added::Full => {
                        let problem = "the check has 100 differences: end it, and go on with a new check after the author decided";
                        refused.push(Refused { index, problems: vec![problem.into()] });
                    }
                }
            }
            check.planned = check.planned.saturating_add(report.planned);
            check.found_again(known);
            if report.ended {
                close(check, true);
            }
            let check = check.clone();
            let known_open = file.known_open(&check);
            Ok((check.summary(check.state(|_| None), known_open), first, stored))
        })?;
        refused.sort_by_key(|one| one.index);
        Ok(Reported { check, first, stored, known: again, refused, unknown })
    };
    let done = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! {
        "check_id" => &done.check.id,
        "stored" => done.stored,
        "known" => done.known,
        "refused" => done.refused.len(),
        "problems" => done.refused.iter().map(|one| one.problems.len()).sum::<usize>(),
        "unknown" => done.unknown.len(),
        "parts" => done.check.parts.total,
        "left" => done.check.parts.left,
        "ended" => done.check.state == CheckState::Ended,
    });
    emit_changed(app, &done.check.id);
    Ok(done)
}

impl StoredCheck {
    /// DRF-FR-JDDW: a new check of the area `design`. A check of the area `built` gets its
    /// area, its parts, and its run from the caller.
    pub fn of_design(request: String, cause: Cause) -> Self {
        Self {
            id: super::start::new_check_id(),
            area: Area::Design,
            request,
            cause,
            continues: None,
            run_id: None,
            created_at: crate::notes::now_rfc3339(),
            commit: None,
            scoped: true,
            parts: Vec::new(),
            differences: Vec::new(),
            end: None,
            started_at: None,
            ended_at: None,
            found_at: None,
            known: BTreeSet::new(),
            planned: 0,
            turn: None,
            rewrites: Vec::new(),
            plannings: Vec::new(),
        }
    }
}

// ---- the follow-up check of the author -------------------------------------------

/// DRF-FR-SZBL: the comment for the agent.
fn next_body(check: &StoredCheck, earlier: &[EarlierEntry]) -> String {
    let line = |text: &str| crate::comments::one_line(text, MAX_REQUEST);
    let part = |part: &Part| {
        let names = [&part.feature_ids[..], &part.specifications[..]].concat();
        format!("- {}: {}", line(&part.title), names.join(", "))
    };
    let parts: Vec<String> = check.parts.iter().map(part).collect();
    let known: Vec<String> =
        earlier.iter().map(|e| format!("- `{}`: {}", e.id, line(&e.question))).collect();
    let known = if known.is_empty() { "- none".to_string() } else { known.join("\n") };
    format!(
        "{DECIDED_LEAD}\n\n\
         - The author wants the next part of the drift check `{}`.\n\n\
         Compare these parts now, as the built-in skill `drift-check` says, and report them with \
         `report_drift` and the check id `{}`. Then answer the author.\n\n\
         The request: \"{}\"\n\n\
         The parts that are left:\n{}\n\n\
         The differences that are known already:\n{known}",
        check.continues.as_deref().unwrap_or_default(),
        check.id,
        line(&check.request),
        parts.join("\n"),
    )
}

/// DRF-FR-SZBL: store the check `check` and start one turn of the default agent for it.
/// Where the turn does not start, the check is gone again.
pub fn start_next<R: Runtime>(
    app: &AppHandle<R>,
    home: &FactoryHome,
    turns: &dyn PlanTurns<R>,
    mut check: StoredCheck,
) -> Result<StoredCheck, FactoryError> {
    let earlier = Project::read(app)?.earlier(&load(home)?);
    let floor = DiscussionTarget::floor();
    let thread = crate::factory::discussions::open_impl(app, &BUFFER, &floor)?;
    let (thread, comment_id) = write_request(app, &thread.id, next_body(&check, &earlier))
        .ok_or_else(FactoryError::state_unavailable)?;
    check.turn = Some(DesignTurn {
        discussion_id: thread.id.clone(),
        comment_id: Some(comment_id.clone()),
        ..DesignTurn::default()
    });
    // The check comes first, so that a turn that ends at once finds it.
    update(home, |file| {
        file.checks.push(check.clone());
        Ok(())
    })?;
    match turns.start(app, &thread, &comment_id) {
        Ok(turn_id) => {
            update(home, |file| {
                let held = file.check_mut(&check.id).and_then(|check| check.turn.as_mut());
                if let Some(turn) = held {
                    turn.turn_id = Some(turn_id.clone());
                }
                Ok(())
            })?;
            if turns.is_over(app, &turn_id) {
                end_turns(app, |turn| turn.turn_id.as_ref() == Some(&turn_id));
            }
            Ok(check)
        }
        Err(reason) => {
            update(home, |file| {
                file.checks.retain(|held| held.id != check.id);
                Ok(())
            })?;
            Err(FactoryError::passed_on(&reason))
        }
    }
}

/// DRF-FR-SZBL: whether the comment `comment_id` started the turn of a follow-up check, so
/// that the turn counts as started by the author.
pub(crate) fn is_start<R: Runtime>(app: &AppHandle<R>, comment_id: &str) -> bool {
    let Ok((_, file)) = load_home(app) else { return false };
    file.checks
        .iter()
        .filter_map(|check| check.turn.as_ref())
        .any(|turn| turn.comment_id.as_deref() == Some(comment_id))
}

// ---- the end of a turn -----------------------------------------------------------

/// DRF-FR-QEZN: end each check whose turn `is_over` names.
fn end_turns<R: Runtime>(app: &AppHandle<R>, is_over: impl Fn(&DesignTurn) -> bool) {
    let Ok((home, file)) = load_home(app) else { return };
    let over = |check: &&StoredCheck| check.turn.as_ref().is_some_and(&is_over);
    let ids: Vec<String> = file.checks.iter().filter(over).map(|check| check.id.clone()).collect();
    for id in ids {
        let op = Op::start(app, &BUFFER, "end_drift_check");
        let ended = update(&home, |file| {
            // A call that came between has another turn, or ended the check.
            if let Some(check) = file.check_mut(&id).filter(|check| over(&&**check)) {
                if check.end.is_none() {
                    close(check, false);
                }
                check.turn = None;
            }
            Ok(())
        });
        match ended {
            Ok(()) => op.done(crate::log_fields! { "check_id" => &id }),
            Err(e) => drop(op.refuse(e)),
        }
        emit_changed(app, &id);
    }
}

/// DRF-FR-QEZN: a turn of the Dashboard conversation ended.
pub fn on_turn_ended<R: Runtime>(app: &AppHandle<R>, turn: &AgentTurn) {
    if !turn.origin.target.is_floor() {
        return;
    }
    end_turns(app, |held| {
        held.agent_id.as_ref() == Some(&turn.agent_id)
            || held.turn_id.as_ref() == Some(&turn.id)
            || (held.comment_id.is_some() && held.comment_id == turn.trigger_comment_id)
    });
}

/// DRF-FR-QEZN: a restart of the application lost the turns that ran.
pub fn on_project_opened<R: Runtime>(app: &AppHandle<R>, turns: &dyn PlanTurns<R>) {
    let goes_on = |turn: &DesignTurn| {
        turn.turn_id.as_ref().is_some_and(|turn_id| !turns.is_over(app, turn_id))
    };
    end_turns(app, |turn| !goes_on(turn));
}
