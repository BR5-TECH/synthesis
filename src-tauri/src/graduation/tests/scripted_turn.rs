//! What one scripted turn does and answers, for the dispatch seam with the
//! execution agent removed (GXD-FR-DRFF).

use super::*;

/// What one scripted turn answers with.
pub(super) enum Answer {
    /// The agent reported the work finished.
    Success,
    /// A review turn's verdict.
    Verdict(ReviewVerdict),
    /// A `result` object of any shape, for the verdicts the loop refuses.
    RawResult(serde_json::Value),
    /// The agent stopped to ask the author something.
    Escalate(Vec<String>),
    /// OPU-FR-YBLE: an escalation of the kind `plan_update`.
    PlanUpdate(crate::tools::agent_exec::protocol::AgentEscalation),
    /// The same, under a reason the test names, so an escalation outside the
    /// rules of ESU-FR-19 can be composed.
    EscalateBecause { reason: String, questions: Vec<String> },
    /// GXD-FR-LBYG: an envelope that claims a change set of its own in its
    /// summary, so a loop that believed one would be caught.
    ClaimingPaths(Vec<String>),
    /// GRL-FR-DNKA: the agent reported it could not do the work, and said what
    /// stopped it.
    ReportedFailure(String),
    /// GRL-FR-DNKA: the agent reported a failure whose message says nothing, so
    /// its summary is the only account there is.
    ReportedFailureWithoutMessage(String),
    /// GRL-FR-DNKA: the agent reported the work finished and said something
    /// about it in its summary — the case that carries an account the review
    /// most needs, because a turn that left part of the work undone reports
    /// success and says the rest here.
    SucceedingWith(String),
    /// The process did not complete.
    Process(ProcessOutcome),
    /// GRL-FR-QKDC: the turn ended, and its answer was refused for this reason.
    Refused(crate::tools::agent_exec::protocol::EnvelopeInvalid),
    /// GRL-FR-PTCE: the vendor did not resume the session it was asked to.
    ResumeUnavailable,
    /// GRL-FR-PTCE: the vendor started a new session in place of the one it
    /// was asked to resume, and reported success there.
    FromAFreshSession,
    /// Nothing was launched at all.
    Unlaunchable(AgentExecutionError),
}

/// What a scripted agent does with the author desk of its turn.
pub(super) type DeskAct = Box<
    dyn Fn(
            std::sync::Arc<dyn crate::tools::author_tools::AuthorDesk>,
        ) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>>
        + Send
        + Sync,
>;

/// One scripted turn: what it writes, what it then answers.
pub(super) struct Turn {
    pub(super) writes: Vec<(String, String)>,
    /// Symbolic links the turn installs, as a dependency install does.
    pub(super) links: Vec<(String, String)>,
    pub(super) deletes: Vec<String>,
    pub(super) removed_dirs: Vec<String>,
    pub(super) answer: Answer,
    /// Something to do inside the turn — cancel the run, move a branch.
    pub(super) side_effect: Option<Box<dyn Fn() + Send + Sync>>,
    /// GXD-FR-NCCQ: what the agent does with the author desk of its turn, as
    /// an agent that calls the author tools does.
    pub(super) desk_act: Option<DeskAct>,
    /// Something to do once the verdict of this review is durable.
    pub(super) after_verdict: Option<Box<dyn Fn() + Send + Sync>>,
    /// The id of the resumable vendor session the answer carries, if any.
    pub(super) session: Option<String>,
    /// EAC-FR-IGXZ: the continuation token the executor reports with that
    /// session.
    pub(super) continuation: Option<String>,
    /// EAC-FR-WLOC: the vendor the executor reports with that session.
    pub(super) vendor: Option<String>,
    /// The session the agent's own envelope reports, where it differs from the
    /// one the executor reports. `None` means the same as `session`.
    pub(super) envelope_session: Option<Option<String>>,
    /// Whether the turn answers as scripted even where the run was stopped
    /// while it ran, as an agent that finished at the same moment does.
    pub(super) ignores_cancellation: bool,
    /// GRD-FR-PDNY: whether the executor could not confirm the turn's
    /// container removed once the turn was stopped.
    pub(super) leaves_container: bool,
    /// GRD-FR-UTTX: the execution time the executor reports for a turn that
    /// completed, so a scenario can spend the run's total time.
    pub(super) duration_ms: u64,
    /// GRL-FR-AXSN: the test says what the verdict answers of the open
    /// findings, nothing included.
    pub(super) scripts_recheck: bool,
}

impl Turn {
    pub(super) fn answering(answer: Answer) -> Self {
        Self {
            writes: Vec::new(),
            links: Vec::new(),
            deletes: Vec::new(),
            removed_dirs: Vec::new(),
            answer,
            side_effect: None,
            desk_act: None,
            after_verdict: None,
            session: None,
            continuation: None,
            vendor: None,
            envelope_session: None,
            ignores_cancellation: false,
            leaves_container: false,
            duration_ms: 0,
            scripts_recheck: false,
        }
    }

    pub(super) fn leaving_the_container(mut self) -> Self {
        self.leaves_container = true;
        self
    }

    pub(super) fn ignoring_cancellation(mut self) -> Self {
        self.ignores_cancellation = true;
        self
    }

    /// GRL-FR-AXSN: a scripted verdict that says nothing of the open findings
    /// answers `resolved` for each one. A test of a re-check scripts its own.
    pub(super) fn answer_open_findings(
        &mut self,
        input: &serde_json::Map<String, serde_json::Value>,
    ) {
        let Answer::Verdict(verdict) = &mut self.answer else { return };
        if verdict.prior_findings.is_empty() && !self.scripts_recheck {
            let open = input.get("open_findings").and_then(|v| v.as_array());
            verdict.prior_findings = open
                .into_iter()
                .flatten()
                .filter_map(|finding| finding.get("id")?.as_str().map(resolved))
                .collect();
        }
    }

    /// A work turn that reports the work finished.
    pub(super) fn work() -> Self {
        Self::answering(Answer::Success)
    }

    /// A work turn that reports the work finished and says something about it.
    pub(super) fn work_saying(summary: &str) -> Self {
        Self::answering(Answer::SucceedingWith(summary.to_string()))
    }

    /// A review turn that lets the work through.
    pub(super) fn ready() -> Self {
        Self::answering(Answer::Verdict(ReviewVerdict {
            prior_findings: Vec::new(),
            verdict: ReviewOutcome::Ready,
            rationale: "The work answers the prompt.".to_string(),
            findings: Vec::new(),
        }))
    }

    /// A review turn that asks for one change of the named severity.
    pub(super) fn revise(severity: ReviewSeverity, description: &str) -> Self {
        Self::answering(Answer::Verdict(ReviewVerdict {
            prior_findings: Vec::new(),
            verdict: ReviewOutcome::Revise,
            rationale: "One thing is not delivered.".to_string(),
            findings: vec![ReviewFinding {
                id: None,
                kind: None,
                severity,
                description: description.to_string(),
                affected_files: vec!["src/panel.ts".to_string()],
                correction: "Write the empty state.".to_string(),
            }],
        }))
    }

    pub(super) fn writing(mut self, path: &str, content: &str) -> Self {
        self.writes.push((path.to_string(), content.to_string()));
        self
    }

    pub(super) fn deleting(mut self, path: &str) -> Self {
        self.deletes.push(path.to_string());
        self
    }

    /// A symbolic link the turn installs, relative to the directory it runs in.
    ///
    /// This is what a project's own dependency install writes, and what the
    /// application must still be able to reclaim afterwards (FSA-FR-ZUCF).
    #[cfg(unix)]
    pub(super) fn linking(mut self, path: &str, target: &str) -> Self {
        self.links.push((path.to_string(), target.to_string()));
        self
    }

    /// Remove a whole directory, as a turn that reorganizes a module does.
    pub(super) fn removing_dir(mut self, path: &str) -> Self {
        self.removed_dirs.push(path.to_string());
        self
    }

    /// GRD-FR-UTTX: the turn completes after `ms` of execution time.
    pub(super) fn taking(mut self, ms: u64) -> Self {
        self.duration_ms = ms;
        self
    }

    /// The answer carries the resumable vendor session `id`.
    pub(super) fn with_session(mut self, id: &str) -> Self {
        self.session = Some(id.to_string());
        self
    }

    /// The executor reports the session `id` with the continuation `token`,
    /// and the agent's own envelope reports `envelope` in its place.
    pub(super) fn with_executor_session(
        mut self,
        id: &str,
        token: &str,
        envelope: Option<&str>,
    ) -> Self {
        self.session = Some(id.to_string());
        self.continuation = Some(token.to_string());
        self.envelope_session = Some(envelope.map(str::to_string));
        self
    }

    /// EAC-FR-WLOC: the executor reports `vendor` as the vendor of the session.
    pub(super) fn with_session_vendor(mut self, vendor: &str) -> Self {
        self.vendor = Some(vendor.to_string());
        self
    }

    /// GXD-FR-NCCQ: the agent calls the author tools of its turn.
    pub(super) fn with_desk(
        mut self,
        act: impl Fn(
                std::sync::Arc<dyn crate::tools::author_tools::AuthorDesk>,
            ) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>>
            + Send
            + Sync
            + 'static,
    ) -> Self {
        self.desk_act = Some(Box::new(act));
        self
    }

    pub(super) fn doing(mut self, side_effect: impl Fn() + Send + Sync + 'static) -> Self {
        self.side_effect = Some(Box::new(side_effect));
        self
    }

    pub(super) fn after_the_verdict(mut self, act: impl Fn() + Send + Sync + 'static) -> Self {
        self.after_verdict = Some(Box::new(act));
        self
    }
}

/// A turn of the scripted agent that ended with `process_outcome`.
pub(super) fn execution(
    process_outcome: ProcessOutcome,
    response: Option<AgentResponseEnvelope>,
    session: Option<String>,
) -> AgentExecution {
    // A process that was stopped has no exit code, and one that exited with an
    // error has a code other than zero, as the real executor reports them.
    let exit_code = match process_outcome {
        ProcessOutcome::NonZeroExit => Some(1),
        ProcessOutcome::Timeout | ProcessOutcome::Cancelled | ProcessOutcome::Terminated => None,
        _ => Some(0),
    };
    AgentExecution {
        process_outcome,
        exit_code,
        response,
        stdout: CapturedStream::default(),
        stderr: CapturedStream::default(),
        duration_ms: 0,
        resume_unavailable: false,
        refusal: None,
        vendor_failure: None,
        session: session.map(|id| SessionRef {
            session_id: Some(id),
            continuation_token: None,
            vendor: None,
        }),
        container_removed: true,
    }
}

/// What the execution directory held when a turn started, read through Git.
pub(super) fn read_git_state(directory: &Path) -> (Option<String>, Vec<String>, Option<String>) {
    let Ok(repo) = git2::Repository::open(directory) else {
        return (None, Vec::new(), None);
    };
    let head = repo.head().ok().and_then(|h| h.peel_to_commit().ok()).map(|c| c.id().to_string());
    let head_tree =
        repo.head().ok().and_then(|h| h.peel_to_commit().ok()).and_then(|c| c.tree().ok());
    let mut opts = git2::DiffOptions::new();
    opts.include_untracked(true).recurse_untracked_dirs(true).include_ignored(false);
    let mut diff_paths: Vec<String> = Vec::new();
    if let Ok(diff) = repo.diff_tree_to_workdir_with_index(head_tree.as_ref(), Some(&mut opts)) {
        for delta in diff.deltas() {
            for file in [delta.new_file(), delta.old_file()] {
                if let Some(path) = file.path() {
                    diff_paths.push(path.to_string_lossy().into_owned());
                }
            }
        }
    }
    diff_paths.sort();
    diff_paths.dedup();

    // The checkout is thrown away when the turn ends, so staging it here costs
    // nothing and is the cheapest way to name the tree it holds.
    let worktree_tree = repo.index().ok().and_then(|mut index| {
        index.add_all(["*"].iter(), git2::IndexAddOption::DEFAULT, None).ok()?;
        index.write_tree().ok().map(|oid| oid.to_string())
    });
    (head, diff_paths, worktree_tree)
}

/// EAC-FR-44: a verdict in the form an agent writes it, with the snake_case
/// names of `review.md`, so the seam reads what a real answer holds.
pub(super) fn agent_form(verdict: &ReviewVerdict) -> serde_json::Value {
    let text = serde_json::to_string(verdict).expect("a verdict");
    let text = text
        .replace("\"affectedFiles\":", "\"affected_files\":")
        .replace("\"priorFindings\":", "\"prior_findings\":");
    serde_json::from_str(&text).expect("the same verdict")
}

/// GRL-FR-AXSN: a re-check that says the finding is fixed.
pub(super) fn resolved(id: &str) -> PriorCheck {
    PriorCheck { id: id.to_string(), status: PriorStatus::Resolved, note: None }
}

/// GRL-FR-AXSN: a re-check that says what is still wrong.
pub(super) fn unresolved(id: &str, note: &str) -> PriorCheck {
    PriorCheck { id: id.to_string(), status: PriorStatus::Unresolved, note: Some(note.to_string()) }
}
