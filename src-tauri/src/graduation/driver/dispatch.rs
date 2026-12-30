//! One turn's dispatch through the seam (`GXD-graduation-execution.md`
//! GXD-FR-KXXB, GXD-FR-IOZU).

use super::turns::*;
use super::*;
use crate::graduation::logs::{self, GraduationLogProducer};
use std::path::Path;

/// One turn to dispatch: where it runs, which part of the loop it is, its
/// input, and the timeout read for this dispatch.
pub(super) struct TurnRequest<'a> {
    pub execution_directory: &'a Path,
    pub part: &'a str,
    pub input: task_input::GraduationTaskInput,
    pub bound: settings::TurnBound,
    /// GRL-FR-QKDC: the session a correction turn resumes, in place of the
    /// one the run's checkpoint names.
    pub resume: Option<SessionRef>,
}

/// GXD-FR-KXXB: one turn is one call through the dispatch seam.
pub(super) async fn execute<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    turn: TurnRequest<'_>,
    cancellation: &CancellationToken,
    dispatch: &dyn seams::GraduationDispatch<R>,
) -> Result<TurnReport, TurnFailure> {
    // GRL-FR-WCZE: a cancelled loop dispatches nothing. The turn reads as a
    // cancelled one, so it settles on the stop the command recorded.
    if cancellation.is_cancelled() {
        logging::log_info(
            app,
            &crate::logging::BUFFER,
            &[Domain::Ai, Domain::Backend],
            "graduation dispatched no turn: the loop was stopped",
            log_fields! { "run_id" => run.id.clone(), "part" => turn.part.to_string() },
        );
        return Ok(not_dispatched());
    }
    let TurnRequest { execution_directory, part, input, bound, resume } = turn;
    let addressable_ids = task_input::addressable_ids(run, &input);
    let task = AgentTaskRequest {
        protocol_version: PROTOCOL_VERSION,
        // GRL-FR-LCSB: a correction turn announces no milestones.
        instruction: if input.correction.is_some() {
            prompts::without_milestones(&prompts::instruction_text_for_run(run, part))
        } else {
            prompts::instruction_text_for_run(run, part)
        },
        input: Some(input.to_map()),
        // GRL-FR-VIAT / GRL-FR-UNKD / GRL-FR-IJTT: every turn of the loop
        // names the shape its own answer must take. The work part is a
        // `merge_work` turn in a merge run.
        result_contract: match part {
            phases::PART_REVIEW => Some(ResultContract::ReviewVerdict),
            phases::PART_PR_SUMMARY => Some(ResultContract::PullRequestSummary),
            phases::PART_WORK => Some(ResultContract::WorkResult),
            // GRL-FR-ZWOV.
            phases::PART_DRIFT_SCOPE => Some(ResultContract::DriftScope),
            phases::PART_DRIFT_COMPARE | phases::PART_DRIFT_CONFIRM => {
                Some(ResultContract::DriftFindings)
            }
            _ => None,
        },
        resume: resume.or_else(|| resume_for(run, part)),
        // GXD-FR-MTVR: the controls are composed from the settings read for
        // this dispatch, and nothing of an earlier turn's controls is reused.
        execution: ExecutionControls {
            cancellation: Cancellation::CallerControlled,
            timeout_ms: bound.limit_ms,
        },
    };
    let turn_kind = task_input::turn_kind_for_run(run, part);
    // FOR-FR-TFKN: the profiles of the Factory item are read when the run is
    // first dispatched, and the run keeps them to its end.
    if run.stage_overrides.is_none() {
        run.stage_overrides =
            crate::factory::orchestrator::run_profiles::stage_overrides_of(app, run);
    }
    // GXD-FR-LTVQ: the token of this dispatch. A loop that a pause left
    // behind ends only its own live turn, and its desk changes nothing of a
    // later dispatch.
    let generation = crate::graduation::live_turn::next_generation();
    crate::graduation::live_escalation::begin_turn(&run.id);
    // GXD-FR-FFJU: a tool-form escalation that a stopped process left on the
    // record belongs to no turn, so the new turn starts without it.
    if run
        .escalation
        .as_ref()
        .is_some_and(|e| e.route == crate::graduation::GraduationEscalationRoute::Tool)
    {
        run.escalation = None;
    }
    // GXD-FR-NCCQ: the author desk of a work, review, merge work, or merge
    // review turn, with the question wait read before this dispatch.
    let desk = turn_kind.announces_milestones().then(|| {
        let origin = if part == phases::PART_REVIEW {
            GraduationEscalationOrigin::Review
        } else {
            GraduationEscalationOrigin::Work
        };
        crate::graduation::live_escalation::GraduationAuthorDesk::new(
            app,
            run,
            generation,
            origin,
            settings::LoopSettings::read(app).question_wait_ms,
        )
    });
    let turn = AgentTurn {
        kind: turn_kind,
        task,
        cancellation: cancellation.clone(),
        workspace: TurnWorkspace {
            directory: execution_directory.to_path_buf(),
            // GXD-FR-SHNW: the run's queue — its stream, or the pinned worktree
            // of a direct run outside a stream.
            queue_key: Some(run.queue_key()),
            // GBX-FR-WTHN / GBX-FR-MRUE: an agent that exchanges its code
            // through a git branch uses the run's branch on the project's
            // GitHub remote. The snapshot keeps out what the run does not
            // commit.
            exchange: Some(ExchangeScope {
                run_id: run.id.clone(),
                remote: Arc::new(crate::git_exchange::GithubExchangeRemote {
                    app: app.clone(),
                    project_key: run.project_key.clone(),
                }),
                ignored: Arc::new(|path: &str| {
                    super::checks_folder::is_check_path(path)
                        || crate::graduation::plan_updates::scratch::is_scratch_path(path)
                }),
            }),
            read_only_bundle: None,
        },
        author: AuthorChannel {
            // GXD-FR-GBBC / RST: the author's messages to the live turn.
            steering: Some(crate::graduation::steering::inbox_for(app, run)),
            // GXD-FR-GBBC / GXD-FR-PQRM: where a permission request waits.
            permissions: Some(Arc::new(crate::graduation::live_turn::GraduationPermissionDesk {
                app: app.clone(),
                run_id: run.id.clone(),
                generation,
            })),
            author_desk: desk
                .clone()
                .map(|desk| desk as Arc<dyn crate::tools::author_tools::AuthorDesk>),
            // GXD-FR-XHRB: with an author desk, also a pull request desk.
            pull_request_desk: desk
                .as_ref()
                .and_then(|_| crate::graduation::pull_request_desk::desk_for(app, run, turn_kind)),
            // GXD-FR-XEFV: the turn continues the milestones its phase and pass
            // already show. An agent with no served tools ignores it.
            milestone_seed: turn_kind
                .announces_milestones()
                .then(|| logs::milestone_seed::milestone_seed(app, run, source_producer(part)))
                .flatten(),
            // GXD-FR-HAQW: what the turn's milestone items may name.
            addressable_ids,
        },
        observers: TurnObservers {
            // GXD-FR-IOZU: what the agent does reaches the run it is doing it
            // for. A turn with no sink is a run the author watches an empty
            // panel for.
            activity: activity_sink(app, run),
            // GXD-FR-IOZU / GLG-FR-QKVI: the record of what the agent did,
            // which the adapter must deliver durably and acknowledged.
            durable_output: Some(durable_sink(app, run, part)),
        },
    };
    // GXD-FR-CYIW / GRD-FR-NHRY: the interval is the turn's own execution, from
    // the moment it is dispatched to the moment it returns. Held on this stack,
    // so it can span no queue wait and no author wait.
    let recorder = crate::graduation::statistics::OperationRecorder::begin(
        crate::graduation::statistics::bucket_for_part(part),
    );
    // GLG-FR-QNLC: the dispatch of each merge turn is a record of the run.
    if run.is_merge() {
        crate::graduation::log_merge_boundary(
            app,
            run,
            crate::graduation::MergeBoundary {
                level: crate::logging::LogLevel::Info,
                domains: &[Domain::Ai, Domain::Backend],
                message: "graduation dispatched a merge turn",
                boundary: "dispatch",
                outcome: "dispatched",
                pass: Some(run.pass()),
                paths: None,
                extra: log_fields! { "turn_kind" => turn.kind.as_str() },
            },
        );
    }
    // IMA-FR-YBGL: one resolution for the live turn and the turn itself.
    // FOR-FR-KNKB: an empty set reads the project stage overrides alone.
    let project_key = run.project_key.clone();
    let overrides = run.stage_overrides.clone().filter(|o| !o.is_empty());
    let agent = dispatch.agent_for(app, &project_key, turn_kind.role(), overrides.as_ref());
    // GXD-FR-LTVQ: the run holds its live turn while the turn runs, durably.
    let live = agent
        .as_ref()
        .ok()
        .map(|agent| crate::graduation::live_turn::live_turn_of(turn_kind, agent.as_ref()));
    let began = live.is_some();
    if let Some(live) = live {
        if let Some(backend) = live.work_backend() {
            run.work_backend = Some(backend);
        }
        crate::graduation::live_turn::begin(&run.id, generation, live);
        let _ = crate::graduation::save_run_logged(app, run, "begin_live_turn");
    }
    let started = std::time::Instant::now();
    let outcome = match agent {
        Ok(agent) => agent.run_turn(turn).await,
        Err(failure) => Err(failure),
    };
    // GXD-FR-LTVQ / GXD-FR-HWRK: the turn returned, so its live turn and
    // every pending permission are cleared. The caller writes the run next.
    // Where a later dispatch of the run began meanwhile, the live turn and
    // the queued messages are of that dispatch, and nothing changes.
    if began && crate::graduation::live_turn::end(&run.id, generation) {
        // RBU-FR-TRVF: a stop leaves them undelivered, as each queued message.
        if part == phases::PART_REVIEW && !cancellation.is_cancelled() {
            crate::graduation::branch_update::handover::deliver_rest(app, run);
        }
        // RST-FR-KCPL: a message the turn did not take is not delivered.
        crate::graduation::undeliver_queued(app, &run.id);
    } else if began {
        logging::log_info(
            app,
            &crate::logging::BUFFER,
            &[Domain::Ai, Domain::Backend],
            "graduation left the live turn of a later dispatch",
            log_fields! { "run_id" => run.id.clone(), "part" => part.to_string() },
        );
    }
    crate::graduation::live_turn::overlay(run);
    // GXD-FR-WWDL / GXD-FR-SDJY / GXD-FR-FFJU: what the tool-form escalation
    // of the turn left, for the loop to settle.
    let left = crate::graduation::live_escalation::end_turn(run, generation);
    if let Some(open) = left.open {
        run.escalation = Some(open);
    }
    // GRD-FR-UTTX / GXD-FR-WWDJ: the turn's execution time counts against the
    // run's total, and the time it waited for the author does not.
    let waited_ms = desk
        .as_ref()
        .map(|desk| u64::try_from(desk.clock.waited().as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0);
    time_budget::charge(run, started, &outcome, bound, waited_ms);
    recorder.finish(app, run);
    // GXD-FR-FIUG / GXD-FR-GXIA: the spend of the turn, for a run of a Factory item.
    crate::factory::spend::turn::record_turn(app, run, part, &outcome);
    // OPU-FR-RFFH: a turn that may not give a plan update has one refused.
    if super::plan_turns::admits_plan_update(run, part) {
        return outcome;
    }
    outcome.map(crate::graduation::plan_updates::refuse_plan_update)
}

/// GRL-FR-WCZE: the answer for a turn that a stopped loop did not dispatch.
fn not_dispatched() -> TurnReport {
    TurnReport::ended(ProcessOutcome::Cancelled, std::time::Instant::now())
}

/// GXD-FR-IOZU: the live activity sink one turn of this run reports through.
///
/// `None` where the application holds no activity store, which costs the live
/// panel and nothing else: no turn is refused over it.
fn activity_sink<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
) -> Option<Arc<dyn crate::implementation_agents::AgentActivitySink>> {
    // AGV: the live panel, which is bounded and evicted.
    let store = app
        .try_state::<Arc<crate::agent_activity::ActivityStore>>()
        .map(|state| state.inner().clone())?;
    let fs = crate::graduation::store_fs(app).ok();
    Some(Arc::new(crate::agent_activity::RunActivitySink::new(app, &run.id, store, fs)))
}

/// GXD-FR-IOZU / GLG-FR-QKVI: the durable activity sink one turn of this run
/// reports through.
///
/// GRS-FR-JQOO: the record is retained for the lifetime of the run record and
/// is what the author reads a finished run back from.
fn durable_sink<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
    part: &str,
) -> Arc<dyn crate::implementation_agents::DurableOutputSink> {
    Arc::new(logs::GraduationActivitySink::new(app, run, source_producer(part)))
}

/// GRS-FR-KJVN: which producer a turn's activity is attributed to.
fn source_producer(part: &str) -> GraduationLogProducer {
    match part {
        phases::PART_REVIEW => GraduationLogProducer::ReviewTurn,
        phases::PART_SEMANTIC_MERGE => GraduationLogProducer::SemanticMergeTurn,
        // GRU-FR-YREV: the turns of a drift run stand in its one working stage.
        phases::PART_DRIFT_SCOPE | phases::PART_DRIFT_COMPARE | phases::PART_DRIFT_CONFIRM => {
            GraduationLogProducer::WorkTurn
        }
        _ => GraduationLogProducer::WorkTurn,
    }
}
