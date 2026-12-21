//! The graduation run's own tests, and the fixture they share.
//!
//! Every scenario here drives the **production loop** with the execution agent
//! removed at the one seam `GXD-graduation-execution.md` GXD-FR-DRFF names. No
//! test reaches a container runtime, an agentic CLI, a provider credential or
//! the network, which is what `../ai/GRL-graduation-loop.md` GRL-FR-GIMN and
//! `GRD-graduation.md` GRD-FR-KVNZ each ask of every behaviour of their module.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use tauri::Manager;
use tempfile::TempDir;

use crate::graduation::*;
use crate::tools::agent_exec::protocol::{
    AgentEscalation, AgentEscalationQuestion, AgentOutcome, AgentResponseEnvelope, SessionRef,
    PROTOCOL_VERSION,
};
use crate::tools::agent_exec::runtime::CapturedStream;
use crate::tools::agent_exec::{
    AgentExecution, AgentExecutionError, AgentExecutionRequest, ProcessOutcome, TurnKind,
};

mod a2a_escalation;
mod activity_stream;
mod archive_support;
mod blocking;
mod change_action_requests;
mod change_apply;
mod change_plan_continue;
mod change_plan_decisions;
mod change_plan_recovery;
mod change_plan_sessions;
mod change_plan_updates;
mod change_rework;
mod change_rework_finish;
mod change_runs;
mod check_folder;
mod check_gate_continue;
mod check_gate_contract;
mod checkout_paths;
mod collaborators;
mod commit_retitle;
mod decision_ledger;
mod direct;
mod direct_lifecycle;
mod direct_message;
mod docker_socket;
mod e2e;
mod escalation_gate;
mod git_support;
mod github_shadow;
mod hold;
mod idle_sandbox;
mod landings;
mod live_index;
mod live_permissions;
mod log_read_command;
mod log_reads;
mod logs;
mod loop_account;
mod loop_claims;
mod loop_driven;
mod merge_input;
mod merge_prompts;
mod merge_records;
mod milestone_prompts;
mod openspec_archive;
mod openspec_archive_candidates;
mod openspec_archive_refusals;
mod openspec_archive_restore;
mod openspec_failures;
mod openspec_image_probe;
mod openspec_merge_notice;
mod openspec_merge_notice_starts;
mod openspec_spec_index;
mod permission_lifecycle;
mod pr_summary;
mod pr_summary_turn;
mod prompts;
mod proof_of_delivery;
mod propose_run;
mod pull_request_end;
mod pull_request_state;
mod pull_request_support;
mod revert_commits;
mod revert_refusals;
mod review_checkout;
mod run_order_writes;
mod run_progress;
mod run_summary;
mod scheduler;
mod scripted_turn;
mod stage_backend_preflight;
mod stage_preflight;
mod standing_work;
mod state_machine;
mod steering_durability;
mod steering_log;
mod stream_hold;
mod target_branch;
mod write_check;

use collaborators::{EveryKeyIsThere, EverythingIsThere, NoCli};
use scripted_turn::{Answer, Turn};

type Runtime = tauri::test::MockRuntime;

// ---------------------------------------------------------------------------
// Fixture
// ---------------------------------------------------------------------------

/// Every line of one durable log stream of a run, decoded.
fn lines_of(
    fx: &Fixture,
    run_id: &str,
    stream: crate::graduation::logs::GraduationLogStream,
) -> Vec<serde_json::Value> {
    let path = crate::graduation::logs::paths_for(&fx.app, run_id)
        .expect("the run's log paths")
        .stream(stream);
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .collect()
}

fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// A project in a real repository, with the run store and the stream store
/// rooted at temporary directories of their own.
struct Fixture {
    app: tauri::AppHandle<Runtime>,
    project: TempDir,
    #[allow(dead_code)]
    store: TempDir,
}

impl Fixture {
    fn new() -> Self {
        let project = TempDir::new().expect("project dir");
        let store = TempDir::new().expect("store dir");
        let root = canonical(project.path());
        let store_root = canonical(store.path());
        init_repo(&root);

        let app = tauri::test::mock_app();
        let handle = app.handle().clone();
        handle.manage(crate::fs::FsAccessState::default());
        handle.manage(crate::project::ProjectState::default());
        handle.manage(crate::streams::StreamState::rooted_at(store_root.clone()));
        handle.manage(std::sync::Arc::new(crate::agent_activity::ActivityStore::new()));
        handle.manage(GraduationState::rooted_at(store_root.clone()));
        handle.manage(crate::graduation::logs::LogRegistry::default());
        // What a push composes (GTC-FR-YHDU). Managed here rather than in the
        // one test that pushes, because a handle holding none of it reports
        // `push_unavailable` from the guard and never reaches the transfer.
        handle.manage(crate::global_settings::GlobalSettingsStore::in_memory());
        handle.manage(crate::github_tokens::GithubTokens::default());
        handle.manage(crate::progress::ProgressRegistry::default());
        // GSU-FR-HIPF: the start's own checks read configuration and
        // verification state rather than a daemon or a registry, so they are
        // exercisable here — with collaborators that reach neither the
        // machine's real filesystem nor its keychain.
        // A home of its own, so a Codex login-folder handoff names a path under
        // this fixture rather than the machine user's real `~/.codex`.
        handle.manage(
            crate::agentic::AgenticIntegrations::new(
                Box::new(EverythingIsThere),
                Box::new(NoCli),
                Box::new(EveryKeyIsThere),
            )
            .with_home(store_root.join("home")),
        );

        handle
            .state::<crate::fs::FsAccessState>()
            .install_for_worktree_and(&root, &store_root)
            .expect("two real directories");
        let access = handle.state::<crate::fs::FsAccessState>().get().expect("an instance");
        let state = handle.state::<crate::project::ProjectState>();
        state.set_root_with_access(root.clone(), Some(access));
        state.set_anchor(root.to_string_lossy().into_owned());
        // The repository machine store, named rather than resolved, so the
        // suite writes into its own tempdir (RMS-FR-ZXHM).
        state.set_store(root.clone());

        Fixture { app: handle, project, store }
    }

    fn root(&self) -> PathBuf {
        canonical(self.project.path())
    }

    /// Hold a stream, so a run enqueued on it stays in its queue.
    ///
    /// `start_graduation` ends by offering the stream's queue a chance to
    /// dispatch (GSU-FR-NCJN). A test about what a start **records** is not a
    /// test about what a turn then does, so it takes the stream first and the
    /// enqueued run waits exactly as one behind another run does.
    fn hold_stream(&self, stream_id: &str) {
        assert!(
            self.app.state::<GraduationState>().claim(
                stream_id,
                "a run this test holds the stream with",
                false,
                crate::project_settings::GraduationConcurrency::limited(1),
                crate::tools::agent_exec::runtime::CancellationToken::new(),
            ),
            "the stream was free to hold"
        );
    }

    /// GSU-FR-GLVQ: make the image preflight pass, so `start_graduation` and
    /// `restart_graduation_run` are reachable.
    ///
    /// Three pieces of configuration and nothing else: a verified CLI vendor,
    /// the image this project commits for it, and a Docker backend the machine
    /// has verified. Nothing is probed, launched or contacted.
    fn allow_execution(&self) {
        use crate::agentic::{AgenticRecord, PathOrigin};
        self.allow_execution_for(AgenticRecord {
            vendor: "claude_code".into(),
            binary_path: Some("/opt/agents/claude".into()),
            path_origin: PathOrigin::Detected,
            ..AgenticRecord::default()
        });
    }

    /// The same, with `record` as the one verified CLI vendor of the machine
    /// and its active integration, and the project's image committed for that
    /// vendor (AIC-FR-33). A Codex record names its auth mode (AIC-FR-UFYH).
    fn allow_execution_for(&self, record: crate::agentic::AgenticRecord) {
        let vendor = record.vendor.clone();
        let store = self.app.state::<crate::global_settings::GlobalSettingsStore>();
        store.save_agentic_registry(vec![record], Some(vendor.clone())).expect("a registry");

        let access = self.app.state::<crate::fs::FsAccessState>().get().expect("an instance");
        let root = crate::fs::RootFs::new(self.root(), access);
        crate::project_settings::save_project_vendor_image_to(
            &root,
            &vendor,
            &crate::project_settings::images::ProjectVendorImage {
                image_name: "acme/agent".into(),
                tag: Some("latest".into()),
                dockerfile: None,
                build_context: None,
            },
        )
        .expect("an image");

        let docker = crate::docker::DockerBackendConfig {
            mode: crate::docker::DockerBackendMode::Bollard,
            endpoint: crate::docker::DockerEndpoint::Automatic,
            cli_path: None,
        };
        store.save_docker_backend(&docker).expect("a backend");
        store
            .record_docker_verification(&docker, "27.0.0", &crate::notes::now_rfc3339())
            .expect("a verification");
    }

    /// The repository every stream and every review checkout is registered in.
    fn repo(&self) -> git2::Repository {
        git2::Repository::open(self.root()).expect("repo")
    }

    /// A work stream on the production path.
    fn stream(&self, name: &str) -> crate::streams::WorkStream {
        crate::streams::create_work_stream(
            self.app.clone(),
            name.to_string(),
            None,
            None,
            Default::default(),
        )
        .expect("a stream")
    }

    /// A real draft in the project, so what a run is attributed to exists.
    ///
    /// A draft that is not there takes its statistics log with it
    /// (`DRS-draft-storage.md` DRS-FR-ZLBK), so a run whose source draft the
    /// fixture never made is counted nowhere.
    fn draft(&self, name: &str) -> String {
        let access = self.app.state::<crate::fs::FsAccessState>().get().expect("an instance");
        let root = crate::fs::RootFs::new(self.root(), access);
        crate::drafts::create_draft_at_root(&root, Some(name)).expect("a draft").draft.id
    }

    /// A queued run over a captured prompt, on the production record shape.
    ///
    /// `start_graduation` is not the route, because its image preflight refuses
    /// on a machine with no container runtime (GSU-FR-GLVQ) and every scenario
    /// here is about what the loop does after a run exists.
    fn enqueue(&self, stream: &crate::streams::WorkStream, prompt: &str) -> GraduationRun {
        self.enqueue_for(stream, prompt, "d1")
    }

    /// The same, over a draft the caller named.
    fn enqueue_for(
        &self,
        stream: &crate::streams::WorkStream,
        prompt: &str,
        draft_id: &str,
    ) -> GraduationRun {
        self.enqueue_with(stream, prompt, draft_id, StandingWork::default())
    }

    /// The same, under a standing-work choice the caller named (GRD-FR-HQPD).
    fn enqueue_with(
        &self,
        stream: &crate::streams::WorkStream,
        prompt: &str,
        draft_id: &str,
        standing_work: StandingWork,
    ) -> GraduationRun {
        self.enqueue_under(stream, prompt, draft_id, standing_work, None)
    }

    /// The same, under a commit message the caller named (GRD-FR-RJFC).
    fn enqueue_under(
        &self,
        stream: &crate::streams::WorkStream,
        prompt: &str,
        draft_id: &str,
        standing_work: StandingWork,
        standing_work_message: Option<String>,
    ) -> GraduationRun {
        let input = CapturedGraduationInput {
            draft_id: draft_id.to_string(),
            draft_name: "editor draft".to_string(),
            prompt: prompt.to_string(),
            prompt_checksum: crate::fs::sha256_bytes(prompt.as_bytes()),
            captured_at: crate::notes::now_rfc3339(),
        };
        let mut run = crate::graduation::commands::new_run(
            &self.project_key(),
            stream,
            input,
            standing_work,
            standing_work_message,
        );
        crate::graduation::save_run(&self.app, &mut run).expect("a saved run");
        run
    }

    fn project_key(&self) -> String {
        self.app.state::<crate::project::ProjectState>().slot_key()
    }

    /// Drive one run to rest, with the agent scripted.
    fn drive(&self, run: &GraduationRun, dispatch: Arc<ScriptedDispatch>) -> GraduationRun {
        crate::graduation::driver::drive_for_test(
            &self.app,
            &run.id,
            &run.queue_key(),
            dispatch as Arc<dyn crate::graduation::driver::GraduationDispatch<Runtime>>,
        );
        self.reload(&run.id)
    }

    /// The same, reporting whether the stream was free to be claimed.
    fn try_drive(&self, run: &GraduationRun, dispatch: Arc<ScriptedDispatch>) -> bool {
        crate::graduation::driver::drive_for_test(
            &self.app,
            &run.id,
            &run.queue_key(),
            dispatch as Arc<dyn crate::graduation::driver::GraduationDispatch<Runtime>>,
        )
    }

    fn reload(&self, run_id: &str) -> GraduationRun {
        crate::graduation::load_run(&self.app, run_id).expect("the run record")
    }

    /// The author's Continue, without the loop starting behind it.
    ///
    /// The scenarios that use this drive the run themselves afterwards, so the
    /// dispatch each one wants is the one it scripts rather than whatever the
    /// queue would have picked up.
    fn continue_run(&self, run: &GraduationRun) -> GraduationRun {
        use tauri::Manager;
        self.app.state::<GraduationState>().set_loop_enabled(false);
        let continued = crate::graduation::continue_graduation_run(
            self.app.clone(),
            run.id.clone(),
            Default::default(),
        )
        .expect("continued");
        self.app.state::<GraduationState>().set_loop_enabled(true);
        continued
    }
}

fn init_repo(root: &Path) -> git2::Repository {
    let repo = git2::Repository::init(root).expect("init");
    {
        let mut config = repo.config().expect("config");
        config.set_str("user.name", "Test Author").unwrap();
        config.set_str("user.email", "test@example.com").unwrap();
        // Set at repository level, which overrides the developer's own global
        // configuration, so one machine cannot run a different check from CI.
        config.set_str("core.excludesFile", "").unwrap();
        config.set_str("core.autocrlf", "false").unwrap();
    }
    std::fs::write(root.join("README.md"), "seed\n").unwrap();
    std::fs::write(root.join(".gitignore"), "target/\n").unwrap();
    let mut index = repo.index().expect("index");
    index.add_all(["*"].iter(), git2::IndexAddOption::DEFAULT, None).expect("add");
    index.write().expect("write");
    let tree = repo.find_tree(index.write_tree().expect("tree")).expect("tree");
    let signature = repo.signature().expect("signature");
    repo.commit(Some("HEAD"), &signature, &signature, "seed", &tree, &[]).expect("commit");
    drop(index);
    drop(tree);
    repo
}

// ---------------------------------------------------------------------------
// The scripted agent
// ---------------------------------------------------------------------------

/// What a scripted turn reports while it runs: two activities the durable
/// stream excludes and two it keeps.
const SCRIPTED_ACTIVITY: [(&str, &str, &str); 4] = [
    ("executor", "invocation", "docker run the-secret-argument-vector"),
    ("executor", "task", "the whole task document"),
    ("stdout", "message", "the scripted turn ran"),
    ("executor", "finished", "completed in 1 ms"),
];

/// What the loop asked of one turn, and what that turn found in front of it.
#[derive(Clone, Debug)]
struct Seen {
    /// `work`, `review` or `semantic_merge`.
    part: String,
    purpose: String,
    pass: u32,
    turn_kind: TurnKind,
    directory: PathBuf,
    /// GXD-FR-IOZU: whether the dispatch carried an activity sink.
    had_activity: bool,
    /// GXD-FR-IOZU: whether the dispatch carried the durable activity sink.
    had_durable_output: bool,
    /// GXD-FR-MTVR: the execution timeout this dispatch was composed under.
    timeout_ms: u64,
    /// GRL-FR-DXLU: the instruction the turn was handed, whole.
    instruction: String,
    input: serde_json::Map<String, serde_json::Value>,
    /// Every file of the execution directory when the turn started, outside
    /// the repository's own admin directory.
    tree: BTreeMap<String, String>,
    /// The revision the execution directory stood at.
    head: Option<String>,
    /// What `git diff HEAD` would name there, untracked files included.
    diff_paths: Vec<String>,
    /// The tree the execution directory's working copy holds.
    worktree_tree: Option<String>,
    /// GXD-FR-XPUR: the vendor session the dispatch asked to resume.
    resume_session: Option<String>,
    /// EAC-FR-IGXZ: the continuation token of that session.
    resume_token: Option<String>,
    /// EAC-FR-WLOC: the vendor of that session.
    resume_vendor: Option<String>,
    /// GRB-FR-TOOU: whether the dispatch carried the semantic-rebase mount.
    semantic_mount: bool,
    /// GXD-FR-SHNW: the run queue the dispatch named as its sandbox scope.
    sandbox_scope: Option<String>,
    /// GBX-FR-WTHN: the run whose exchange branch the dispatch named.
    exchange_run: Option<String>,
    /// EAC-FR-DWBS: the project key the dispatch named its VM with.
    project_key: String,
    /// EAC-FR-43: the result contract the task named.
    result_contract: Option<crate::tools::agent_exec::protocol::ResultContract>,
}

impl Seen {
    fn instruction_field(&self, key: &str) -> Option<String> {
        self.input.get(key).and_then(|v| v.as_str()).map(str::to_string)
    }

    /// How many entries a list field holds, whatever their shape.
    fn list_len(&self, key: &str) -> usize {
        self.input.get(key).and_then(|v| v.as_array()).map(|list| list.len()).unwrap_or(0)
    }

    fn path_list(&self, key: &str) -> Vec<String> {
        self.input
            .get(key)
            .and_then(|v| v.as_array())
            .map(|list| list.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
            .unwrap_or_default()
    }
}

/// The dispatch seam with the execution agent removed (GXD-FR-DRFF).
///
/// No command, project setting or provider record selects this over the
/// production one: a substitution is a test's act rather than a configuration.
struct ScriptedDispatch {
    turns: Mutex<std::collections::VecDeque<Turn>>,
    seen: Mutex<Vec<Seen>>,
    /// What the turn dispatched last does once its verdict is durable.
    after_verdict: Mutex<Option<Box<dyn Fn() + Send + Sync>>>,
    /// OFP-FR-BZDP: the answers of the image probe, in order. An empty list
    /// answers an image with OpenSpec 1.17.0.
    probes: Mutex<std::collections::VecDeque<ProbeAnswer>>,
    /// How many image probes the loop made.
    probed: Mutex<usize>,
}

/// What one image probe answers.
pub(super) type ProbeAnswer = Result<
    crate::tools::agent_exec::image_probe::ImageProbeOutcome,
    crate::tools::agent_exec::AgentExecutionError,
>;

/// An image probe that exited with `status` and printed `stdout`.
pub(super) fn probe_answer(status: Option<i32>, stdout: &str) -> ProbeAnswer {
    probe_ended(crate::tools::agent_exec::runtime::RunEnd::Exited, status, stdout)
}

/// An image probe that ended by `end` with `status` and printed `stdout`.
pub(super) fn probe_ended(
    end: crate::tools::agent_exec::runtime::RunEnd,
    status: Option<i32>,
    stdout: &str,
) -> ProbeAnswer {
    Ok(crate::tools::agent_exec::image_probe::ImageProbeOutcome::Ran(
        crate::tools::agent_exec::image_probe::ImageProbe {
            end,
            exit_status: status,
            stdout: stdout.as_bytes().to_vec(),
            stderr: Vec::new(),
        },
    ))
}

impl ScriptedDispatch {
    fn new(turns: Vec<Turn>) -> Arc<Self> {
        Arc::new(Self {
            turns: Mutex::new(turns.into_iter().collect()),
            seen: Mutex::new(Vec::new()),
            after_verdict: Mutex::new(None),
            probes: Mutex::new(std::collections::VecDeque::new()),
            probed: Mutex::new(0),
        })
    }

    /// OFP-FR-BZDP: the answers of the next image probes.
    pub(super) fn script_probes(&self, answers: Vec<ProbeAnswer>) {
        self.probes.lock().unwrap().extend(answers);
    }

    /// How many image probes the loop made.
    pub(super) fn probes_taken(&self) -> usize {
        *self.probed.lock().unwrap()
    }

    fn seen(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }

    fn turns_taken(&self) -> usize {
        self.seen.lock().unwrap().len()
    }

    /// The turns of one part, in the order the loop dispatched them.
    fn of_part(&self, part: &str) -> Vec<Seen> {
        self.seen().into_iter().filter(|seen| seen.part == part).collect()
    }
}

/// Every file under `root`, named relative to it, with its content.
///
/// The repository's own admin entry is left out: it is Git's bookkeeping rather
/// than anything a turn was given to read.
pub(super) fn tree_under(root: &Path) -> BTreeMap<String, String> {
    let mut out: BTreeMap<String, String> = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(rel) = path.strip_prefix(root) else {
                continue;
            };
            let rel = rel.to_string_lossy().replace('\\', "/");
            if rel == ".git" || rel.starts_with(".git/") {
                continue;
            }
            if path.is_dir() {
                stack.push(path);
            } else {
                out.insert(rel, std::fs::read_to_string(&path).unwrap_or_default());
            }
        }
    }
    out
}

/// What the execution directory held when a turn started, read through Git.
fn read_git_state(directory: &Path) -> (Option<String>, Vec<String>, Option<String>) {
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

impl crate::graduation::driver::GraduationDispatch<Runtime> for ScriptedDispatch {
    fn probe_graduation_image<'a>(
        &'a self,
        _app: &'a tauri::AppHandle<Runtime>,
        _project_key: &'a str,
        _request: crate::tools::agent_exec::image_probe::ImageProbeRequest,
    ) -> crate::graduation::driver::seams::ProbeFuture<'a> {
        *self.probed.lock().unwrap() += 1;
        let answer = self
            .probes
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(|| probe_answer(Some(0), "1.17.0\n"));
        Box::pin(async move { answer })
    }

    fn review_verdict_recorded(&self) {
        // Taken before it runs: an act can reach the store and this seam again.
        let act = self.after_verdict.lock().unwrap().take();
        if let Some(act) = act {
            act();
        }
    }

    fn dispatch_graduation_turn<'a>(
        &'a self,
        _app: &'a tauri::AppHandle<Runtime>,
        project_key: &'a str,
        request: AgentExecutionRequest,
    ) -> crate::graduation::driver::DispatchFuture<'a> {
        let directory = request.execution_directory.clone();
        let cancellation = request.cancellation.clone();
        let input = request.task.input.clone().unwrap_or_default();
        let request = std::sync::Arc::new(request);
        let (head, diff_paths, worktree_tree) = read_git_state(&directory);
        self.seen.lock().unwrap().push(Seen {
            part: input.get("part").and_then(|v| v.as_str()).unwrap_or_default().to_string(),
            purpose: input.get("purpose").and_then(|v| v.as_str()).unwrap_or_default().to_string(),
            pass: input.get("pass").and_then(|v| v.as_u64()).unwrap_or_default() as u32,
            turn_kind: request.turn_kind,
            directory: directory.clone(),
            had_activity: request.activity.is_some(),
            had_durable_output: request.durable_output.is_some(),
            timeout_ms: request.task.execution.timeout_ms,
            instruction: request.task.instruction.clone(),
            input,
            tree: tree_under(&directory),
            head,
            diff_paths,
            worktree_tree,
            resume_session: request
                .task
                .resume
                .as_ref()
                .and_then(|resume| resume.session_id.clone()),
            resume_token: request
                .task
                .resume
                .as_ref()
                .and_then(|resume| resume.continuation_token.clone()),
            resume_vendor: request.task.resume.as_ref().and_then(|resume| resume.vendor.clone()),
            semantic_mount: request.supplementary_mount.is_some(),
            sandbox_scope: request.sandbox_scope.as_ref().map(|scope| scope.queue_key.clone()),
            exchange_run: request.exchange.as_ref().map(|scope| scope.run_id.clone()),
            project_key: project_key.to_string(),
            result_contract: request.task.result_contract,
        });

        let mut turn = self.turns.lock().unwrap().pop_front().unwrap_or_else(|| {
            panic!(
                "the loop dispatched a turn nobody scripted: part {:?}, purpose {:?}",
                self.seen.lock().unwrap().last().map(|s| s.part.clone()),
                self.seen.lock().unwrap().last().map(|s| s.purpose.clone()),
            )
        });
        *self.after_verdict.lock().unwrap() = turn.after_verdict.take();
        Box::pin(async move {
            for (path, content) in &turn.writes {
                let target = directory.join(path);
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent).unwrap();
                }
                std::fs::write(target, content).unwrap();
            }
            #[cfg(unix)]
            for (path, target) in &turn.links {
                let link = directory.join(path);
                if let Some(parent) = link.parent() {
                    std::fs::create_dir_all(parent).unwrap();
                }
                let _ = std::fs::remove_file(&link);
                std::os::unix::fs::symlink(target, &link).unwrap();
            }
            for path in &turn.deletes {
                let _ = std::fs::remove_file(directory.join(path));
            }
            for path in &turn.removed_dirs {
                let _ = std::fs::remove_dir_all(directory.join(path));
            }
            if let Some(side_effect) = turn.side_effect.as_ref() {
                side_effect();
            }
            // EAC-FR-32 / EAC-FR-34 / EAC-FR-VSNM: the executor reports what it
            // did through the sinks it was given. The live sink receives every
            // kind with its payload. The durable sink receives the safe kinds
            // alone, without a payload, and the first failure it answers ends
            // delivery and stops the turn (EAC-FR-DWGS, EAC-FR-IRKZ, EAC-FR-DUTR).
            let mut durable_failure = None;
            for (channel, kind, summary) in SCRIPTED_ACTIVITY {
                let at = crate::notes::now_rfc3339();
                if let Some(sink) = request.activity.as_ref() {
                    sink.activity(crate::tools::agent_exec::AgentActivityEvent {
                        at: at.clone(),
                        channel,
                        kind,
                        summary: summary.to_string(),
                        payload: format!("RAW PAYLOAD OF {kind}"),
                        payload_truncated: false,
                    });
                }
                let Some(durable) = request.durable_output.as_ref() else {
                    continue;
                };
                if durable_failure.is_some() || !crate::tools::agent_exec::is_safe_kind(kind) {
                    continue;
                }
                if let Err(failure) = durable.record(crate::tools::agent_exec::DurableActivity {
                    record_id: crate::notes::new_note_id(),
                    at,
                    channel,
                    kind,
                    summary: summary.to_string(),
                }) {
                    durable_failure = Some(failure);
                }
            }
            if let Some(failure) = durable_failure {
                return Err(AgentExecutionError::DurableOutputFailed(
                    crate::tools::agent_exec::DurableOutputFailure {
                        container_removed: !turn.leaves_container,
                        ..failure
                    },
                ));
            }
            // EAC-FR-25: the executor honours the cancellation token, so a turn
            // stopped while it ran reports that rather than an answer.
            if cancellation.is_cancelled() && !turn.ignores_cancellation {
                return Ok(AgentExecution {
                    container_removed: !turn.leaves_container,
                    ..execution(ProcessOutcome::Cancelled, None, None)
                });
            }

            let mut summary = "scripted".to_string();
            let mut reported: Option<crate::tools::agent_exec::protocol::AgentFailure> = None;
            if let Answer::ClaimingPaths(claimed) = &turn.answer {
                summary = format!("I wrote {}", claimed.join(", "));
            }
            if let Answer::SucceedingWith(said) = &turn.answer {
                summary = said.clone();
            }
            if let Answer::ReportedFailureWithoutMessage(said) = &turn.answer {
                summary = said.clone();
            }
            let (outcome, result, escalation) = match turn.answer {
                Answer::Unlaunchable(error) => return Err(error),
                Answer::Process(process_outcome) => {
                    return Ok(execution(process_outcome, None, turn.session));
                }
                Answer::Refused(reason) => {
                    return Ok(AgentExecution {
                        refusal: Some(reason),
                        container_removed: !turn.leaves_container,
                        ..execution(ProcessOutcome::InvalidStructuredOutput, None, turn.session)
                    });
                }
                Answer::ResumeUnavailable => {
                    return Ok(AgentExecution {
                        resume_unavailable: true,
                        ..execution(ProcessOutcome::Terminated, None, None)
                    });
                }
                Answer::FromAFreshSession => {
                    return Ok(AgentExecution {
                        resume_unavailable: true,
                        session: Some(SessionRef {
                            session_id: Some("s2".to_string()),
                            continuation_token: None,
                            vendor: None,
                        }),
                        ..execution(
                            ProcessOutcome::Completed,
                            Some(AgentResponseEnvelope {
                                protocol_version: PROTOCOL_VERSION,
                                outcome: AgentOutcome::Success,
                                summary: summary.clone(),
                                // GRL-FR-IJTT: a scripted success passes the
                                // check gate as a real one does.
                                result: object_of(passing_record()),
                                failure: None,
                                escalation: None,
                                session: None,
                                metadata: None,
                            }),
                            None,
                        )
                    });
                }
                // GRL-FR-IJTT: a scripted success carries a passing check
                // record, so it passes the check gate as a real one does.
                Answer::Success => (AgentOutcome::Success, object_of(passing_record()), None),
                Answer::SucceedingWith(_) => {
                    (AgentOutcome::Success, object_of(passing_record()), None)
                }
                // GXD-FR-LBYG: the claim is in the summary the turn reports.
                Answer::ClaimingPaths(_) => {
                    (AgentOutcome::Success, object_of(passing_record()), None)
                }
                Answer::ReportedFailureWithoutMessage(_) => {
                    reported = Some(crate::tools::agent_exec::protocol::AgentFailure {
                        code: "could_not_finish".to_string(),
                        message: String::new(),
                        retryable: false,
                    });
                    (AgentOutcome::Failure, None, None)
                }
                Answer::ReportedFailure(message) => {
                    reported = Some(crate::tools::agent_exec::protocol::AgentFailure {
                        code: "could_not_finish".to_string(),
                        message,
                        retryable: false,
                    });
                    (AgentOutcome::Failure, None, None)
                }
                Answer::Verdict(verdict) => {
                    let value = serde_json::to_value(&verdict).expect("a verdict");
                    (AgentOutcome::Success, object_of(value), None)
                }
                Answer::RawResult(value) => (AgentOutcome::Success, object_of(value), None),
                Answer::EscalateBecause { reason, questions } => (
                    AgentOutcome::EscalationRequired,
                    None,
                    Some(AgentEscalation {
                        kind: None,
                        reason,
                        questions: questions
                            .into_iter()
                            .map(|question| AgentEscalationQuestion {
                                question,
                                options: Vec::new(),
                            })
                            .collect(),
                    }),
                ),
                Answer::PlanUpdate(escalation) => {
                    (AgentOutcome::EscalationRequired, None, Some(escalation))
                }
                Answer::Escalate(questions) => (
                    AgentOutcome::EscalationRequired,
                    None,
                    Some(AgentEscalation {
                        kind: None,
                        reason: "Only the author can settle this.".to_string(),
                        questions: questions
                            .into_iter()
                            .map(|question| AgentEscalationQuestion {
                                question,
                                options: Vec::new(),
                            })
                            .collect(),
                    }),
                ),
            };
            let mut completed = execution(
                ProcessOutcome::Completed,
                Some(AgentResponseEnvelope {
                    protocol_version: PROTOCOL_VERSION,
                    outcome,
                    summary: summary.clone(),
                    result,
                    failure: reported,
                    escalation,
                    session: turn
                        .envelope_session
                        .clone()
                        .unwrap_or_else(|| turn.session.clone())
                        .map(|id| SessionRef {
                            session_id: Some(id),
                            continuation_token: None,
                            vendor: None,
                        }),
                    metadata: None,
                }),
                turn.session.clone(),
            );
            if let (Some(session), Some(token)) = (completed.session.as_mut(), &turn.continuation) {
                session.continuation_token = Some(token.clone());
            }
            if let Some(session) = completed.session.as_mut() {
                session.vendor = turn.vendor.clone();
            }
            completed.duration_ms = turn.duration_ms;
            Ok(completed)
        })
    }
}

/// GRL-FR-IJTT: the check record of a scripted success: one full check that
/// finished with exit status 0.
pub(super) fn passing_record() -> serde_json::Value {
    serde_json::json!({
        "checks": [{
            "name": "tests",
            "command": "run the project's tests",
            "finished": true,
            "exit_status": 0
        }]
    })
}

fn object_of(value: serde_json::Value) -> Option<serde_json::Map<String, serde_json::Value>> {
    match value {
        serde_json::Value::Object(map) => Some(map),
        _ => None,
    }
}

fn execution(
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
