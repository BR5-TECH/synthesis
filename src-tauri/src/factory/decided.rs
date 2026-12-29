//! The author's decisions about the Factory, each with its entry in the decision
//! record (`CTL-conversation-timeline.md` CTL-FR-XMCN to CTL-FR-WDIJ).
//!
//! The commands of the author's surfaces call these functions. An agent, the merge
//! rule, an automatic start, and the Maintainer call the operations themselves, so
//! they write no entry. An entry says what the operation did, so each function
//! reads the answer before it writes one.

use std::collections::HashSet;

use tauri::{AppHandle, Runtime};

use crate::comments::{self, one_line, FactorySurface};
use crate::conversation::decisions::{counted, MAX_ANSWER_CHARS};
use crate::conversation::{
    record_author_decision, record_undo, Decided, DecisionKind as Kind, DecisionSubject, Place,
    SubjectKind,
};
use crate::flow_validation::model::Kind as ItemKind;
use crate::graduation::FollowUpDecision;
use crate::logging::{LogBuffer, LogSink};
use crate::project_settings::factory_settings::Focus;

use super::brief::model::FactoryBrief;
use super::brief::ops as brief;
use super::inbox::accept::{accept_impl, AcceptResult, AcceptedItem, Chosen};
use super::inbox::model::{InboxItem, InboxKind, RecommendedAnswer};
use super::merge_rule::model::MergeReason;
use super::orchestrator::effects::FactoryEffects;
use super::orchestrator::go::model::{Go, GoAnswer, GoScope};
use super::orchestrator::go::package;
use super::orchestrator::go::run::go_impl;
use super::orchestrator::model::{
    ApprovalState, FactoryItem, FactoryState, FeatureTasksAnswer, Hold, ProposalDecision,
    QueueChange, StartResult,
};
use super::orchestrator::ops_create_tasks::{add_feature_tasks_impl, CreateTasks};
use super::orchestrator::ops_go_tasks::go_feature_tasks_impl;
use super::orchestrator::ready::{self, ApprovalAnswer};
use super::orchestrator::store::{home, load, StateFile};
use super::orchestrator::{ops_control, plan::read_plan, start};
use super::spend::model::{Spend, SpendLimit, SpendScope};
use super::FactoryError;

/// What each function of this module works with.
pub struct Author<'a, R: Runtime> {
    pub app: &'a AppHandle<R>,
    pub buffer: &'static LogBuffer,
    pub effects: &'a dyn FactoryEffects<R>,
    /// CTL-FR-FCTC: where the author decided.
    pub place: Place,
}

/// GRD-FR-MXTR: send back the item that the run `run_id` belongs to, and answer
/// the new run id. `None` for a run of no item. A refusal starts with its code.
pub fn send_back_run_of_item<R: Runtime>(
    app: &AppHandle<R>,
    effects: &dyn FactoryEffects<R>,
    run_id: &str,
    instruction: &str,
) -> Option<Result<String, String>> {
    let home = super::orchestrator::store::home(app).ok()?;
    let store = match super::orchestrator::store::load(&home) {
        Ok(store) => store,
        Err(error) => return Some(Err(refusal_text(error))),
    };
    let item_id = store.item_of_run(run_id)?;
    let author = Author { app, buffer: &crate::logging::BUFFER, effects, place: Place::default() };
    Some(author.send_back(item_id, instruction).map_err(refusal_text))
}

fn refusal_text(error: FactoryError) -> String {
    match error.message.starts_with(&error.code) {
        true => error.message,
        false => format!("{}: {}", error.code, error.message),
    }
}

/// The accepted text of a focus or of an instruction, as a part of the words.
fn quoted(text: &str) -> String {
    one_line(text, MAX_ANSWER_CHARS)
}

impl<R: Runtime> Author<'_, R> {
    fn record(&self, kind: Kind, subject: DecisionSubject, words: String) {
        record_author_decision(self.app, Decided::new(kind, subject, words, self.place.clone()));
    }

    /// A decision against what an agent proposed, or against work of the plan.
    pub(super) fn record_refused(&self, kind: Kind, subject: DecisionSubject, words: String) {
        let decided = Decided::new(kind, subject, words, self.place.clone()).refused_if(true);
        record_author_decision(self.app, decided);
    }

    fn state(&self) -> Option<StateFile> {
        home(self.app).and_then(|home| load(&home)).ok()
    }

    /// A plan item, or an ad-hoc item, by its id.
    fn item(&self, item_id: &str) -> DecisionSubject {
        let planned = read_plan(self.app).ok().and_then(|plan| {
            plan.item(item_id).map(|i| (i.name.clone(), i.kind == ItemKind::Milestone))
        });
        let (name, milestone) = planned
            .or_else(|| Some((self.state()?.adhoc_item(item_id)?.name.clone(), false)))
            .unwrap_or_else(|| (item_id.to_string(), false));
        let kind = if milestone { SubjectKind::Milestone } else { SubjectKind::Item };
        DecisionSubject::new(kind, item_id, name)
    }

    /// One item by its name, or the count of several. `None` for no item.
    fn items(&self, ids: &[String]) -> Option<DecisionSubject> {
        match ids {
            [] => None,
            [one] => Some(self.item(one)),
            several => Some(DecisionSubject {
                name: counted(several.len(), "item"),
                ..DecisionSubject::project()
            }),
        }
    }

    /// The decision about a proposal that the comment `comment_ref` of the
    /// Dashboard conversation holds.
    fn about_proposal(&self, decided: Decided, comment_ref: &str) -> Option<Decided> {
        let project = crate::project::OpenProject::open_project_state(self.app)?;
        let store = project.require_store().ok()?;
        let of_floor = comments::find_open_factory_discussion(&store, FactorySurface::Floor, None)?;
        let holds = of_floor.comments.iter().any(|c| c.id == comment_ref);
        holds.then(|| decided.asked_in(&of_floor.id, comment_ref))
    }

    fn record_proposal(&self, decided: Decided, comment_ref: &str) {
        let decided = self.about_proposal(decided.clone(), comment_ref).unwrap_or(decided);
        record_author_decision(self.app, decided);
    }

    pub fn approve(
        &self,
        item_id: &str,
        plan_revision: &str,
    ) -> Result<ApprovalAnswer, FactoryError> {
        // An approval of what is approved already decides nothing (CTL-FR-BIEO).
        let approved = || {
            let state = self.state()?;
            let held = state.approval(item_id)?;
            Some((held.fingerprint.clone(), held.hld_hashes.clone()))
        };
        let before = approved();
        let answer =
            ready::approve_and_mark(self.app, self.buffer, self.effects, item_id, plan_revision)?;
        if before.is_none() || before != approved() {
            let subject = self.item(item_id);
            let words = format!("You approved {}", subject.name);
            self.record(Kind::Approve, subject, words);
        }
        Ok(answer)
    }

    /// A revoked approval takes back the decision to approve (CTL-FR-AXKT).
    pub fn revoke(&self, item_id: &str) -> Result<ApprovalAnswer, FactoryError> {
        let answer = ready::revoke_and_mark(self.app, self.buffer, self.effects, item_id)?;
        let words = format!("You took back the approval of {}", self.item(item_id).name);
        record_undo(self.app, Kind::Approve, item_id, &words, self.place.clone());
        Ok(answer)
    }

    pub fn merge(
        &self,
        item_id: &str,
        expected_head: &str,
        accept: Vec<MergeReason>,
    ) -> Result<FactoryItem, FactoryError> {
        let item = super::merge_rule::ops::merge_item_impl(
            self.app,
            self.buffer,
            self.effects,
            item_id,
            expected_head,
            accept,
        )?;
        let subject = self.item(item_id);
        let words = format!("You merged {}", subject.name);
        self.record(Kind::Merge, subject, words);
        Ok(item)
    }

    pub fn restart(&self, item_id: &str) -> Result<String, FactoryError> {
        let run_id = start::restart_item_impl(self.app, self.buffer, self.effects, item_id)?;
        let subject = self.item(item_id);
        let words = format!("You started {} again", subject.name);
        self.record(Kind::Restart, subject, words);
        Ok(run_id)
    }

    pub fn send_back(&self, item_id: &str, instruction: &str) -> Result<String, FactoryError> {
        let run_id =
            start::send_back_item_impl(self.app, self.buffer, self.effects, item_id, instruction)?;
        let subject = self.item(item_id);
        let words = format!("You sent back {}: {}", subject.name, quoted(instruction));
        self.record(Kind::SendBack, subject, words);
        Ok(run_id)
    }

    /// The items that started, wait for a slot, or are held for a condition. A
    /// refused item is no start.
    pub fn start_runs(
        &self,
        item_ids: Vec<String>,
        hold: Vec<Hold>,
    ) -> Result<StartResult, FactoryError> {
        let result =
            start::start_factory_runs_impl(self.app, self.buffer, self.effects, item_ids, hold)?;
        let accepted: Vec<String> = [&result.started, &result.queued, &result.held]
            .into_iter()
            .flatten()
            .cloned()
            .collect();
        if let Some(subject) = self.items(&accepted) {
            let words = format!("You started {}", subject.name);
            self.record(Kind::Start, subject, words);
        }
        Ok(result)
    }

    pub fn create_tasks(&self, args: CreateTasks<'_>) -> Result<FeatureTasksAnswer, FactoryError> {
        let (feature_id, approve) = (args.feature_id.to_string(), args.approve);
        let answer = add_feature_tasks_impl(self.app, self.buffer, self.effects, args)?;
        if answer.complete {
            let subject = self.item(&feature_id);
            let approved = if approve { ", and approved them" } else { "" };
            let count = counted(answer.tasks.len(), "task");
            let words = format!("You created {count} for {}{approved}", subject.name);
            self.record(Kind::Plan, subject, words);
        }
        Ok(answer)
    }

    /// FOR-FR-GXWP: a Go with the approval, and else new work of the plan.
    pub fn go_tasks(
        &self,
        feature_id: &str,
        task_ids: &[String],
        approve: bool,
    ) -> Result<FeatureTasksAnswer, FactoryError> {
        let answer = go_feature_tasks_impl(
            self.app,
            self.buffer,
            self.effects,
            feature_id,
            task_ids,
            approve,
        )?;
        let items: Vec<String> = answer.tasks.iter().filter_map(|t| t.item_id.clone()).collect();
        if let Some(subject) = self.items(&items).filter(|_| answer.complete) {
            let (kind, words) = match approve {
                true => (Kind::Go, format!("You gave the go for {}", subject.name)),
                false => (Kind::Plan, format!("You added {} to the plan", subject.name)),
            };
            self.record(kind, subject, words);
        }
        Ok(answer)
    }

    pub fn resume(&self) -> Result<FactoryState, FactoryError> {
        let paused = self.state().is_some_and(|state| state.pause.is_some());
        let state = ops_control::resume_impl(self.app, self.buffer, self.effects)?;
        if paused {
            let words = "You resumed new runs".to_string();
            self.record(Kind::Resume, DecisionSubject::project(), words);
        }
        Ok(state)
    }

    pub fn change_queue(
        &self,
        change: QueueChange,
        plan_revision: &str,
    ) -> Result<FactoryState, FactoryError> {
        let steps = change.len();
        let state =
            ops_control::apply_impl(self.app, self.buffer, self.effects, change, plan_revision)?;
        if steps > 0 {
            let words = "You changed the order of the work".to_string();
            self.record(Kind::Queue, DecisionSubject::project(), words);
        }
        Ok(state)
    }

    pub fn decide_queue(
        &self,
        proposal_id: &str,
        decision: ProposalDecision,
        plan_revision: &str,
    ) -> Result<FactoryState, FactoryError> {
        let proposals = self.state().map(|state| state.queue_proposals).unwrap_or_default();
        let state = ops_control::decide_impl(
            self.app,
            self.buffer,
            self.effects,
            proposal_id,
            decision,
            plan_revision,
        )?;
        let words = match decision {
            ProposalDecision::Accept => "You accepted the new order of the work",
            ProposalDecision::Reject => "You kept the order of the work",
        };
        let decided =
            Decided::new(Kind::Queue, DecisionSubject::project(), words, self.place.clone())
                .refused_if(decision == ProposalDecision::Reject);
        let proposal = proposals.iter().find(|p| p.id == proposal_id);
        self.record_proposal(decided, proposal.map_or("", |p| &p.comment_ref));
        Ok(state)
    }

    pub fn set_focus(&self, focus: Option<Focus>) -> Result<FactoryBrief, FactoryError> {
        let stored = || {
            let root = super::settings::project_root(self.app).ok()?;
            super::settings::read_record(&root).ok()?.focus
        };
        let before = stored();
        let brief = brief::set_focus_impl(self.app, self.buffer, self.effects, focus)?;
        let after = stored();
        if before != after {
            let words = match &after {
                Some(focus) => format!("You set the goal: {}", quoted(&focus.text)),
                None => "You removed the goal".to_string(),
            };
            self.record(Kind::Focus, DecisionSubject::project(), words);
        }
        Ok(brief)
    }

    pub fn decide_focus(
        &self,
        proposal_id: &str,
        decision: ProposalDecision,
    ) -> Result<FactoryBrief, FactoryError> {
        let proposal = self.state().and_then(|state| state.focus_proposal);
        let brief =
            brief::decide_focus_impl(self.app, self.buffer, self.effects, proposal_id, decision)?;
        let text = proposal.as_ref().map(|p| quoted(&p.text)).unwrap_or_default();
        let words = match decision {
            ProposalDecision::Accept => format!("You accepted the goal: {text}"),
            ProposalDecision::Reject => format!("You did not take the goal: {text}"),
        };
        let decided =
            Decided::new(Kind::Focus, DecisionSubject::project(), words, self.place.clone())
                .refused_if(decision == ProposalDecision::Reject);
        self.record_proposal(decided, proposal.as_ref().map_or("", |p| &p.comment_ref));
        Ok(brief)
    }

    pub fn set_limit(
        &self,
        scope: SpendScope,
        limit: Option<SpendLimit>,
    ) -> Result<Spend, FactoryError> {
        let stored = || {
            let root = super::settings::project_root(self.app).ok()?;
            let limits = super::settings::read_record(&root).ok()?.limits;
            limits.into_iter().find(|l| Some(&l.scope) == scope.limit_scope().as_ref())
        };
        let before = stored();
        let spend = super::spend::ops::set_limit_impl(self.app, self.buffer, scope.clone(), limit)?;
        let after = stored();
        if before != after {
            let subject = match &scope {
                SpendScope::Milestone { item_id } => self.item(item_id),
                SpendScope::Release { name } => release(name),
                SpendScope::Project => DecisionSubject::project(),
            };
            let words = match &after {
                Some(limit) => {
                    let money = limit.money.map(|m| format!("{m} USD"));
                    let tokens = limit.tokens.map(|t| format!("{t} tokens"));
                    let parts: Vec<String> = [money, tokens].into_iter().flatten().collect();
                    format!("You set the limit of {} to {}", subject.name, parts.join(" and "))
                }
                None => format!("You removed the limit of {}", subject.name),
            };
            self.record(Kind::Limit, subject, words);
        }
        Ok(spend)
    }

    /// The subject of a Go, read before it runs: a package is no plan item then.
    fn scope_subject(&self, scope: &GoScope) -> DecisionSubject {
        match scope {
            GoScope::Feature { item_id } | GoScope::Milestone { item_id } => self.item(item_id),
            GoScope::Release { name } => release(name),
            GoScope::Items { item_ids } => {
                self.items(item_ids).unwrap_or_else(DecisionSubject::project)
            }
            GoScope::Package { discussion_id, proposal_id, row_key, .. } => {
                let title = crate::project::OpenProject::open_project_state(self.app)
                    .and_then(|project| project.require_store().ok())
                    .and_then(|store| {
                        crate::map_plan::proposals_in(&store, discussion_id)
                            .into_iter()
                            .find(|p| p.id == *proposal_id)?
                            .rows
                            .iter()
                            .find(|row| row.key == *row_key)
                            .map(|row| row.title().to_string())
                    });
                let name = title.unwrap_or_else(|| "the package".to_string());
                DecisionSubject { kind: SubjectKind::Item, reference: None, name }
            }
        }
    }

    /// CTL-FR-YXNG, CTL-FR-BIEO: one entry for the whole Go, with what it approved
    /// and what it started. A Go that is not complete is not done yet.
    pub fn go(&self, go: Go) -> Result<GoAnswer, FactoryError> {
        let before = self.go_facts();
        let resumed = before.as_ref().is_some_and(|b| b.scopes.contains(&go.scope.stored()));
        let subject = self.scope_subject(&go.scope);
        let seen: HashSet<String> = go.seen.iter().map(|s| s.id.clone()).collect();
        let answered = crate::conversation::answering::answers_go(self.app, &self.place);
        let package = package::parts(&go.scope).filter(|_| answered);
        let package = package.map(|(discussion, id, ..)| (discussion.to_string(), id.to_string()));
        // MPR-FR-GOKE: no Go to answer, so the agent hears of the rows alone.
        let tell_rows = || {
            if let Some((discussion, proposal)) = &package {
                crate::map_plan::follow_up_of(self.app, discussion, proposal);
            }
        };
        let answer = go_impl(self.app, self.buffer, self.effects, go, answered)?;
        if !answer.complete {
            tell_rows();
            return Ok(answer);
        }
        let new = |now: HashSet<String>, was: fn(&GoFacts) -> &HashSet<String>| {
            // A Go that goes on after a failure also counts what its first part
            // did to the items that the author saw.
            let old = |id: &String| {
                before.as_ref().is_some_and(|b| was(b).contains(id))
                    && !(resumed && seen.contains(id))
            };
            now.into_iter().filter(|id| !old(id)).count()
        };
        let approved = new(approved_in(&answer.state), |b| &b.approved);
        let started = new(started_in(&answer.state), |b| &b.started);
        let level = before.is_none_or(|b| b.level != level_of(&answer.state));
        if approved > 0 || started > 0 || resumed || level {
            // The orchestrator starts the other ready items later and by itself, so
            // they are no part of this act.
            let mut parts = Vec::new();
            if approved > 0 {
                parts.push(format!("{} approved", counted(approved, "item")));
            }
            if started > 0 {
                parts.push(format!("{started} started"));
            }
            let what =
                if parts.is_empty() { String::new() } else { format!(": {}", parts.join(", ")) };
            let words = format!("You gave the go for {}{what}", subject.name);
            self.record(Kind::Go, subject, words);
        } else {
            tell_rows();
        }
        Ok(answer)
    }

    fn go_facts(&self) -> Option<GoFacts> {
        let state = ops_control::get_state_impl(self.app, self.buffer, self.effects).ok()?;
        Some(GoFacts {
            approved: approved_in(&state),
            started: started_in(&state),
            level: level_of(&state),
            scopes: state.gos.into_iter().map(|go| go.scope).collect(),
        })
    }
}

impl<R: Runtime> Author<'_, R>
where
    AppHandle<R>: LogSink + Clone + Send + 'static,
{
    /// DIB-FR-EEKX: each recommendation that was applied is a decision about an
    /// item of its own, so each one has an entry.
    pub fn accept_inbox(&self, chosen: &[Chosen]) -> Result<Vec<AcceptedItem>, FactoryError> {
        let before =
            super::inbox::ops::list_impl(self.app, self.buffer, self.effects).unwrap_or_default();
        let stored = self.state();
        let answers = accept_impl(self.app, self.buffer, self.effects, chosen)?;
        for (one, answer) in chosen.iter().zip(&answers) {
            let item = before.iter().find(|i| i.id == one.id);
            if let Some(item) = item.filter(|_| answer.result == AcceptResult::Applied) {
                self.record_recommended(item, one.answer, stored.as_ref());
            }
        }
        Ok(answers)
    }

    fn record_recommended(
        &self,
        item: &InboxItem,
        answer: RecommendedAnswer,
        stored: Option<&StateFile>,
    ) {
        let accepted = answer == RecommendedAnswer::Accept;
        let Some(reference) = &item.proposal_ref else { return };
        let mut place = Place::inbox(&item.id);
        place.discussion_id.clone_from(&self.place.discussion_id);
        let verb = if accepted { "accepted" } else { "dismissed" };
        let (kind, words, comment_ref) = match item.kind {
            // The acceptance of the edits writes its own entry, because one that
            // stopped in the middle is refused here and still accepted some.
            InboxKind::HldHunk => return,
            // DIB-FR-LQZG.
            InboxKind::Go => {
                let done = super::inbox::reject::Done::all_of(item);
                return self.record_work_rejected(item, &done, place);
            }
            InboxKind::FollowUp => {
                let run_id = item.run_id.as_deref().unwrap_or_default();
                let of = (run_id, reference.id.as_str());
                let decision = match answer {
                    RecommendedAnswer::Accept => FollowUpDecision::Accept,
                    RecommendedAnswer::Dismiss => FollowUpDecision::Dismiss,
                };
                crate::graduation::record_follow_up_decision(self.app, of, decision, place);
                return;
            }
            InboxKind::QueueProposal => {
                let proposal = stored
                    .and_then(|state| state.queue_proposals.iter().find(|p| p.id == reference.id));
                (
                    Kind::Queue,
                    format!("You {verb} the new order of the work"),
                    proposal.map(|p| &p.comment_ref),
                )
            }
            InboxKind::FocusProposal => {
                let proposal = stored.and_then(|state| state.focus_proposal.as_ref());
                let text = proposal.map(|p| quoted(&p.text)).unwrap_or_default();
                (
                    Kind::Focus,
                    format!("You {verb} the goal: {text}"),
                    proposal.map(|p| &p.comment_ref),
                )
            }
            _ => return,
        };
        let decided =
            Decided::new(kind, DecisionSubject::project(), words, place).refused_if(!accepted);
        self.record_proposal(decided, comment_ref.map_or("", String::as_str));
    }
}

/// A release has no id of its own.
fn release(name: &str) -> DecisionSubject {
    DecisionSubject { name: format!("release {name}"), ..DecisionSubject::project() }
}

/// What a Go is compared with.
struct GoFacts {
    approved: HashSet<String>,
    started: HashSet<String>,
    level: String,
    scopes: Vec<GoScope>,
}

fn approved_in(state: &FactoryState) -> HashSet<String> {
    let approved = state.items.iter().filter(|i| i.approval == ApprovalState::Approved);
    approved.map(|i| i.item_id.clone()).collect()
}

/// The items with a run that counts, and the ones whose start waits for a slot. A
/// `discarded` run does not count, so a Go that starts its item again is a start.
fn started_in(state: &FactoryState) -> HashSet<String> {
    let started = state.items.iter().filter(|i| i.start_accepted || i.latest_run.is_some());
    started.map(|i| i.item_id.clone()).collect()
}

/// The levels and the merge rules of the project, as one text to compare.
fn level_of(state: &FactoryState) -> String {
    format!("{:?} {:?}", state.autonomy, state.merge_rule)
}
