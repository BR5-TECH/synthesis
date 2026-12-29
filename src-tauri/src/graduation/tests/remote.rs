//! Which turn leaves this computer, and which run continues by itself
//! (`../../../../specifications/core/REX-remote-execution.md`).

use std::sync::Arc;

use super::*;
use crate::compute::commands::ComputeState;
use crate::compute::folders::HostFolder;
use crate::compute::ledger::{EndReason, Ledger, MachineRecord, Placement, SessionRecord};
use crate::compute::manager::{ComputeManager, SshConnector};
use crate::compute::provider::{PriceQuote, Quote};
use crate::compute::registry::{
    cloud_host_ssh_id, DestroyWhen, ProviderKind, ProviderRecord, Registry,
};
use crate::compute::size::{MachineSize, SizeQuote};
use crate::compute::tests::MemorySecrets;
use crate::compute::{ComputeError, ERR_PROVIDER_MISSING, ERR_TOKEN_REJECTED};
use crate::graduation::record::{PullRequestState, RunPullRequest};
use crate::graduation::remote_run::vm_ends;
use crate::implementation_agents::protocol::{AgentTaskRequest, Cancellation, ExecutionControls};
use crate::implementation_agents::ExchangeScope;
use crate::project_settings::executor_pool::{write_executor_pool_to, ExecutorPool, ImageDelivery};
use crate::project_settings::machine_sizes;
use crate::tools::agent_exec::remote::prepare::Delivery;
use crate::tools::agent_exec::sandbox::SandboxScope;
use crate::tools::agent_exec::{AgentExecutionError, AgentExecutionRequest};

impl Fixture {
    /// The compute state of the application over `ledger`, with one SSH host
    /// and one VM vendor in the settings.
    pub(super) fn compute(&self, ledger: Arc<Ledger>) {
        let secrets = Arc::new(MemorySecrets::default());
        let mut registry = Registry::new(secrets.clone());
        // The vendor of a test answers nothing, so an end stays on its record.
        registry.adapters =
            Arc::new(|_, _| Err(ComputeError::new(ERR_TOKEN_REJECTED, "No vendor here.")));
        let manager = ComputeManager::new(ledger, registry, secrets, Arc::new(SshConnector));
        self.app.manage(ComputeState::with(Arc::new(manager)));
        let provider = |id: &str, kind| ProviderRecord {
            id: id.to_string(),
            label: id.to_string(),
            kind,
            host_fingerprint: Some("SHA256:box".to_string()),
            max_runs: Some(1),
            max_machines: 2,
            confirmed_price: Some(crate::compute::provider::PriceQuote {
                hourly: 0.012,
                currency: "EUR".to_string(),
            }),
            ..Default::default()
        };
        self.app
            .state::<crate::global_settings::GlobalSettingsStore>()
            .save_compute_providers(vec![
                provider("box", ProviderKind::Ssh),
                provider("cloud", ProviderKind::Hetzner),
                // CLH-FR-EHCZ: no pool offers a cloud host.
                provider(&cloud_host_ssh_id("one"), ProviderKind::Ssh),
            ])
            .expect("providers");
    }

    pub(super) fn project_fs(&self) -> crate::fs::RootFs {
        let access = self.app.state::<crate::fs::FsAccessState>().get().expect("an instance");
        crate::fs::RootFs::new(self.root(), access)
    }
}

fn turn_of(fx: &Fixture, turn_kind: TurnKind) -> AgentExecutionRequest {
    AgentExecutionRequest {
        author_desk: None,
        pull_request_desk: None,
        exchange: Some(ExchangeScope {
            run_id: "run-1".to_string(),
            remote: Arc::new(crate::git_exchange::test_support::BareRemote {
                path: fx.root(),
                token: None,
                calls: Default::default(),
            }),
            ignored: Arc::new(|_| false),
        }),
        sandbox_scope: Some(SandboxScope { queue_key: "stream-1".to_string() }),
        turn_kind,
        execution_directory: fx.root(),
        // The launch is decided before the task is read.
        task: AgentTaskRequest {
            protocol_version: 1,
            instruction: "Do it.".to_string(),
            input: None,
            result_contract: None,
            resume: None,
            execution: ExecutionControls {
                timeout_ms: 60_000,
                cancellation: Cancellation::CallerControlled,
            },
        },
        cancellation: Default::default(),
        activity: None,
        durable_output: None,
        supplementary_mount: None,
        milestone_seed: None,
        addressable_ids: Vec::new(),
    }
}

// REX-FR-TRGT, REX-FR-LOCL, REX-FR-KIND, REX-FR-BULD, EXP-FR-KEEP, EXP-FR-HERE: which turn
// goes to another machine, with which provider and which image way.
#[test]
fn a_turn_leaves_this_computer_only_on_a_remote_executor() {
    use ImageDelivery::{Auto, Build, Ship};
    use TurnKind::{DriftCheck, PrMaintenance, Review, SemanticRebase, Work};
    let fx = Fixture::new();
    let ledger = Arc::new(Ledger::in_memory());
    fx.compute(ledger.clone());
    let root = fx.project_fs();

    // The provider and whether the image is built, or the code of a refusal.
    type Expected = Result<Option<(&'static str, bool)>, &'static str>;
    let rows: [(Option<&str>, ImageDelivery, TurnKind, Expected); 9] = [
        (None, Ship, Work, Ok(None)),
        (Some("box"), Ship, Work, Ok(Some(("box", false)))),
        (Some("box"), Build, Review, Ok(Some(("box", true)))),
        (Some("cloud"), Ship, Work, Ok(Some(("cloud", false)))),
        // The project has no Dockerfile.
        (Some("cloud"), Auto, Work, Ok(Some(("cloud", false)))),
        (Some("gone"), Ship, Work, Err(ERR_PROVIDER_MISSING)),
        (Some("box"), Ship, SemanticRebase, Ok(None)),
        (Some("box"), Ship, PrMaintenance, Ok(None)),
        (Some("box"), Ship, DriftCheck, Ok(None)),
    ];
    for (provider, image_delivery, turn_kind, expected) in rows {
        let pool = ExecutorPool { image_delivery, ..Default::default() };
        write_executor_pool_to(&root, &pool).expect("a pool");
        ledger
            .place(Placement {
                project_key: fx.project_key(),
                queue_key: "stream-1".to_string(),
                provider_id: provider.map(str::to_string),
                stopped: None,
            })
            .expect("a placement");

        let launch = crate::graduation::remote_run::launch_of(
            &fx.app,
            &fx.project_key(),
            &root,
            &turn_of(&fx, turn_kind),
        );

        let got = match &launch {
            Ok(None) => Ok(None),
            Ok(Some(launch)) => Ok(Some((
                launch.provider.id.as_str(),
                launch.image_way.delivery("claude_code") != Delivery::Ship,
            ))),
            Err(AgentExecutionError::RemoteFailed(error)) => Err(error.code),
            Err(other) => panic!("{other:?}"),
        };
        assert_eq!(got, expected, "{provider:?} {turn_kind:?}");
    }

    // MSZ-FR-UGBM: the size of the project is that of its new VMs.
    ledger
        .place(Placement {
            project_key: fx.project_key(),
            queue_key: "stream-1".to_string(),
            provider_id: Some("cloud".to_string()),
            stopped: None,
        })
        .expect("a placement");
    let size = MachineSize { server_type: "cx53".to_string(), disk: None };
    let price = PriceQuote { hourly: 0.05, currency: "EUR".to_string() };
    let quote = Quote { price, architecture: Some("amd64".to_string()), extra_cost: false };
    let store = fx.app.state::<crate::global_settings::GlobalSettingsStore>();
    let cloud = store.load_compute_providers().expect("providers").remove(1);
    let terms = cloud.clone().with_size(size.clone()).spend_terms();
    let quote = SizeQuote { quote, terms };
    machine_sizes::write(&root, &cloud, Some(size), Some(quote)).expect("a size");
    let turn = turn_of(&fx, Work);
    let launch = crate::graduation::remote_run::launch_of(&fx.app, &fx.project_key(), &root, &turn);
    assert_eq!(launch.unwrap().unwrap().provider.server_type, "cx53");
}

pub(super) fn within_the_deadline(done: impl Fn() -> bool, failure: &str) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !done() {
        assert!(std::time::Instant::now() < deadline, "{failure}");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

// REX-FR-QUIT, REX-FR-KILL: the exit of the application and a discard mark the
// run, so that its remote turn knows what the cancel means.
#[test]
fn an_exit_and_a_discard_mark_the_run() {
    let fx = Fixture::new();
    let stream = fx.stream("panel");
    let run = fx.enqueue(&stream, "Write the panel.");

    crate::graduation::interrupt_running(
        &fx.app,
        GraduationInterruptionReason::ApplicationShutdown,
    );

    assert!(crate::tools::agent_exec::remote::is_detached(&run.id));
    assert!(!crate::tools::agent_exec::remote::is_discarded(&run.id));
    crate::graduation::discard_graduation_run(
        fx.app.clone(),
        run.id.clone(),
        None,
        Default::default(),
    )
    .expect("discarded");
    assert!(crate::tools::agent_exec::remote::is_discarded(&run.id));
}

// CPV-FR-DEST, REX-FR-LKAA: the deletion of a stream ends what it holds on
// other machines.
#[test]
fn the_deletion_of_a_stream_ends_its_remote_folders() {
    let fx = Fixture::new();
    let ledger = Arc::new(Ledger::in_memory());
    fx.compute(ledger.clone());
    let stream = fx.stream("panel");
    // The folder of a provider that is gone needs no connection.
    let folder = HostFolder {
        provider_id: "gone".to_string(),
        project_key: fx.project_key(),
        stream_key: stream.id.clone(),
        path: "/home/agent/.synthesis/streams/s".to_string(),
        ended: false,
    };
    ledger.change(|data| data.folders.push(folder)).expect("a folder");

    crate::streams::delete_work_stream(fx.app.clone(), stream.id, true, true, Default::default())
        .expect("the stream is deleted");

    within_the_deadline(|| ledger.read().folders.is_empty(), "the folder record stays");
}

// REX-FR-KILL, REX-FR-LKAA, CPV-FR-FRJR: the end of a run forgets its sessions,
// a run with no stream ends its folder too, and the end of its VM is recorded
// before the vendor hears of it.
#[test]
fn the_end_of_a_run_ends_what_it_left_on_other_machines() {
    let fx = Fixture::new();
    let ledger = Arc::new(Ledger::in_memory());
    fx.compute(ledger.clone());
    let stream = fx.stream("panel");
    let mut run = fx.enqueue(&stream, "Write the panel.");
    run.stream_id = String::new();
    run.direct_target = Some(crate::graduation::DirectTarget {
        worktree_path: "/work/tree".to_string(),
        worktree_name: "tree".to_string(),
        branch: "topic".to_string(),
    });
    // What a provider that is gone held needs no connection.
    let folder = HostFolder {
        provider_id: "gone".to_string(),
        project_key: run.project_key.clone(),
        stream_key: format!("{}\u{1f}{}", run.queue_key(), run.id),
        path: "/home/agent/.synthesis/streams/s".to_string(),
        ended: false,
    };
    let session = SessionRecord {
        provider_id: "gone".to_string(),
        project_key: run.project_key.clone(),
        run_id: run.id.clone(),
        session: "synth-1".to_string(),
        ..Default::default()
    };
    let machine = MachineRecord {
        id: "synth-vm".to_string(),
        provider_id: "cloud".to_string(),
        project_key: run.project_key.clone(),
        stream_key: run.queue_key(),
        ready: true,
        created_at_ms: crate::compute::manager::system_now_ms(),
        lifetime_minutes: 480,
        ..Default::default()
    };
    ledger
        .change(|data| {
            data.folders.push(folder);
            data.sessions.push(session);
            data.machines.push(machine);
        })
        .expect("what the run left");
    let end = || ledger.machine("synth-vm").and_then(|machine| machine.end);

    crate::graduation::exchange_cleanup::delete_run_exchange_branch(&fx.app, &run);
    assert_eq!(end(), None, "a queued run needs its VM");

    run.state = GraduationRunState::Completed;
    crate::graduation::exchange_cleanup::delete_run_exchange_branch(&fx.app, &run);
    assert_eq!(end().map(|end| end.reason), Some(EndReason::RunEnded));

    within_the_deadline(
        || ledger.read().sessions.is_empty() && ledger.read().folders.is_empty(),
        "the records stay",
    );
}

// REX-FR-AUTO: the first queue read after a start continues a run that has a
// session it did not read, and leaves a run that has none.
#[test]
fn the_first_queue_read_continues_a_run_with_an_unread_session() {
    let fx = Fixture::new();
    let ledger = Arc::new(Ledger::in_memory());
    fx.compute(ledger.clone());
    fx.app.state::<GraduationState>().set_loop_enabled(false);
    let stopped = |name: &str| {
        let stream = fx.stream(name);
        let mut run = fx.enqueue(&stream, "Write the panel.");
        run.state = GraduationRunState::Interrupted;
        run.interruption = Some(GraduationInterruption {
            reason: GraduationInterruptionReason::ApplicationShutdown,
            at: crate::notes::now_rfc3339(),
            detail: String::new(),
            resume_requested_at: None,
        });
        crate::graduation::save_run(&fx.app, &mut run).expect("saved");
        run
    };
    let plain = stopped("plain");
    let remote = stopped("remote");
    ledger
        .put_session(SessionRecord {
            project_key: remote.project_key.clone(),
            run_id: remote.id.clone(),
            part: "work".to_string(),
            session: "synth-1".to_string(),
            started: true,
            ..Default::default()
        })
        .expect("a session");
    let left = |id: &str| {
        let run = fx.reload(id);
        run.interruption.is_some_and(|stop| stop.resume_requested_at.is_none())
            && run.state == GraduationRunState::Interrupted
    };

    crate::graduation::list_graduation_queue(fx.app.clone(), Default::default()).expect("a queue");

    within_the_deadline(|| !left(&remote.id), "the run did not continue");
    assert!(left(&plain.id), "a run with no session waits for the author");
}

// RNV-FR-STRT, GRD-FR-SVRS: the service of an environment continues each run that
// its end stopped, but only when it can read the credentials of the turns. A
// laptop with no key can open the project before that. A run that the author
// paused stays as it is. A run whose container an earlier service left continues
// too, because that container is gone.
#[test]
fn a_service_continues_its_runs_when_the_credentials_can_be_read() {
    use crate::graduation::remote_run::{credentials_arrived, ContinuesByItself};
    let fx = Fixture::new();
    fx.compute(Arc::new(Ledger::in_memory()));
    fx.app.manage(ContinuesByItself::default());
    fx.app.state::<GraduationState>().set_loop_enabled(false);
    let stopped = |name: &str, reason| {
        let stream = fx.stream(name);
        let mut run = fx.enqueue(&stream, "Write the panel.");
        run.state = GraduationRunState::Interrupted;
        run.interruption = Some(GraduationInterruption {
            reason,
            at: crate::notes::now_rfc3339(),
            detail: String::new(),
            resume_requested_at: None,
        });
        crate::graduation::save_run(&fx.app, &mut run).expect("saved");
        run.id
    };
    let ended = stopped("ended", GraduationInterruptionReason::ApplicationShutdown);
    let paused = stopped("paused", GraduationInterruptionReason::AuthorPause);
    let blocked = |name: &str| {
        let stream = fx.stream(name);
        let mut run = fx.enqueue(&stream, "Write the panel.");
        let code = crate::graduation::driver::AGENT_CONTAINER_RUNNING;
        crate::graduation::transitions::block(&fx.app, &mut run, code, "", "", "work").unwrap();
        run.id
    };
    let left = blocked("left");
    let waits = |id: &str| {
        let run = fx.reload(id);
        run.interruption.is_some_and(|stop| stop.resume_requested_at.is_none())
            && run.state == GraduationRunState::Interrupted
    };

    crate::graduation::list_graduation_queue(fx.app.clone(), Default::default()).expect("a queue");
    assert!(waits(&ended) && waits(&paused), "nothing starts without credentials");

    let rests = |id: &str| fx.reload(id).blocker.is_some();
    assert!(rests(&left));
    fx.app.state::<ContinuesByItself>().allow(Some("9999-01-01T00:00:00Z".to_string()));
    credentials_arrived(&fx.app);
    within_the_deadline(|| !rests(&left), "the container of an earlier service is gone");
    assert_eq!(fx.reload(&left).checkpoint.block_attempts, 0, "no failed attempt of the run");
    // A laptop that opens the project at this moment continues no run again.
    let state = fx.app.state::<ContinuesByItself>();
    assert!(!state.begins(&left) && !state.begins(&ended));
    state.did_not(&left);
    assert!(state.begins(&left), "one that did not continue is tried again");
    within_the_deadline(|| !waits(&ended), "the run did not continue");
    assert!(waits(&paused), "the author paused this one");
}

// RNV-FR-STRT: only a run that rested on its container before this start of the
// service continues, and not one that the author paused.
#[test]
fn a_run_is_free_when_its_container_is_gone() {
    use crate::graduation::remote_run::rests_on_a_gone_container;
    use GraduationRunState::{AwaitingAuthor, Blocked, Queued};
    const START: &str = "2026-01-01T10:00:05Z";
    const HELD: &str = crate::graduation::driver::AGENT_CONTAINER_RUNNING;
    let pause = |asked: Option<&str>| {
        Some(GraduationInterruption {
            reason: GraduationInterruptionReason::AuthorPause,
            at: String::new(),
            detail: String::new(),
            resume_requested_at: asked.map(str::to_string),
        })
    };
    let before = "2026-01-01T10:00:04Z";
    for (state, code, stop, updated, start, free) in [
        (Blocked, HELD, None, before, Some(START), true),
        (AwaitingAuthor, HELD, None, before, Some(START), true),
        (Blocked, HELD, pause(Some(before)), before, Some(START), true),
        (Blocked, HELD, pause(None), before, Some(START), false),
        (Blocked, HELD, None, START, Some(START), true),
        (Blocked, HELD, None, "2026-01-01T10:00:06Z", Some(START), false),
        (Blocked, HELD, None, before, None, false),
        (Blocked, "another", None, before, Some(START), false),
        (Queued, HELD, None, before, Some(START), false),
    ] {
        let mut run = GraduationRun::new_for_test("r", "d", updated);
        run.state = state;
        run.interruption = stop;
        run.blocker = Some(GraduationBlocker {
            code: code.to_string(),
            message: String::new(),
            clears_by: String::new(),
            attempt: 1,
            cause: None,
            detail: None,
            diagnostics: Vec::new(),
        });
        let found = rests_on_a_gone_container(&run, start);
        assert_eq!(found, free, "{state:?} {code} {updated} {start:?}");
    }
}

// CPV-FR-PUVF, CPV-FR-AUDK: which state of a run ends its VM, for each end
// choice, and which other run of its queue keeps the VM.
#[test]
fn a_vm_ends_with_its_run_as_the_provider_says() {
    use DestroyWhen::{LimitsOnly, Merged, WorkDone};
    use GraduationRunState::{Completed, Discarded, Failed, Interrupted, Queued, Waiting};
    let run = |id: &str, stream: &str, state| GraduationRun {
        id: id.to_string(),
        stream_id: stream.to_string(),
        state,
        ..super::merge_input::bare_task_run()
    };
    let with_open = |state| GraduationRun {
        pull_request: Some(RunPullRequest {
            number: 1,
            url: String::new(),
            state: PullRequestState::Open,
            head: String::new(),
            base: String::new(),
            created_at: String::new(),
            state_checked_at: String::new(),
        }),
        ..run("r1", "s1", state)
    };
    let alone = |state| run("r1", "s1", state);
    for (when, ended, other, expected) in [
        (Merged, alone(Completed), None, true),
        (Merged, with_open(Completed), None, false),
        (Merged, with_open(Waiting), None, false),
        (Merged, alone(Discarded), None, true),
        (Merged, alone(Failed), None, false),
        (Merged, alone(Interrupted), None, false),
        (WorkDone, with_open(Waiting), None, true),
        (WorkDone, alone(Discarded), None, true),
        (LimitsOnly, alone(Discarded), None, false),
        (Merged, alone(Completed), Some(run("r2", "s1", Queued)), false),
        (Merged, alone(Completed), Some(run("r2", "s1", Waiting)), false),
        (Merged, alone(Completed), Some(run("r2", "s1", Completed)), true),
        (Merged, alone(Completed), Some(run("r2", "s2", Queued)), true),
        (WorkDone, alone(Completed), Some(run("r2", "s1", Waiting)), true),
        (WorkDone, alone(Completed), Some(run("r2", "s1", Queued)), false),
    ] {
        let note = format!("{when:?} {:?} {:?}", ended.state, other.as_ref().map(|o| o.state));
        let runs = std::iter::once(ended.clone()).chain(other).collect();
        let queue = GraduationQueue { runs, ..Default::default() };
        assert_eq!(vm_ends(when, &ended, &queue), expected, "{note}");
    }
}
