//! A turn on a remote machine, through the executor, with a real `tmux`, a real
//! `git` and a real git remote. The machine is this computer, and `docker` and
//! the agent on it are scripts (REX-FR-ENTR).

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, Ordering};

use super::*;
use crate::compute::ledger::{Ledger, MachineRecord};
use crate::compute::manager::{ComputeManager, Lease};
use crate::compute::provider::{ComputeProvider, PriceQuote, VendorMachine};
use crate::compute::registry::{ProviderKind, ProviderRecord, Registry};
use crate::compute::tests::{
    fake_programs, FakeProvider, FixedConnector, LocalMachine, MemorySecrets,
};
use crate::git_exchange::test_support::{commit_all, read, write, BareRemote};
use crate::git_exchange::{ExchangeEndpoint, ExchangeError, ExchangeRemote, ERR_NO_REMOTE};
use crate::github_tokens::SecretStore as _;
use crate::tools::agent_exec::exchange_turn::ExchangeScope;
use crate::tools::agent_exec::remote::prepare::{BuildSpec, ImageWay, LocalImage, LocalImages};
use crate::tools::agent_exec::remote::{detach_run, Reconnect, RemoteLaunch, RemoteStatus};
use crate::tools::agent_exec::sandbox::SandboxScope;

mod edits;
mod faults;

const GIT_TOKEN: &str = "ghp-remote-test-token";
/// The VM that a test puts in the ledger.
const HELD_VM: &str = "synth-held-vm";

/// `docker` of the machine: it loads an image as a marker file, and a `run`
/// starts the entrypoint of the launch in the folder of the workspace mount.
const DOCKER: &str = r#"#!/bin/sh
S="$FAKE_STATE"
case "$1" in
  info) [ ! -f "$S/no-access" ]; exit ;;
  version) echo amd64; exit 0 ;;
  image) [ -f "$S/image" ] || exit 1; [ "$3" = --format ] && echo '["claude"]'; exit 0 ;;
  load)
    [ -f "$S/load-fails" ] && { echo "unexpected EOF" >&2; exit 1; }
    cat >/dev/null; : >"$S/image"; echo load >>"$S/loads"; exit 0 ;;
  buildx) [ ! -f "$S/no-buildx" ]; exit ;;
  build)
    [ -f "$S/build-fails" ] && { echo "no space left on device" >&2; exit 1; }
    [ -f "$S/hold-build" ] && { echo $$ >"$S/build-pid"; sleep 30; }
    echo "${DOCKER_BUILDKIT:-classic}" >>"$S/builder"
    : >"$S/image"; echo build >>"$S/loads"; exit 0 ;;
  rm) echo "$3" >>"$S/removed"; exit 0 ;;
  run) shift ;;
esac
printf '%s\n' "$@" >>"$S/argv"
workdir=; entry=
while [ $# -gt 0 ]; do
  case "$1" in
    --rm|--init|--interactive) shift ;;
    --workdir) workdir=$2; shift 2 ;;
    --entrypoint) entry=$2; shift 2 ;;
    --mount)
      source=${2#*source=}; source=${source%%,*}
      target=${2#*target=}; target=${target%%,*}
      [ "$target" = "$workdir" ] && cd "$source"
      case "$source" in */sessions/*) export FAKE_SESSIONS="$source" ;; esac
      shift 2 ;;
    --*) shift 2 ;;
    *) break ;;
  esac
done
shift
exec "$entry" "$@"
"#;

/// The agent in the container. It waits for `go` where the test holds it.
const CLAUDE: &str = r#"#!/bin/sh
S="$FAKE_STATE"
cat >"$S/task"
printf '%s' "$CLAUDE_CODE_OAUTH_TOKEN" >"$S/token_seen"
git status --porcelain >"$S/status"
git log --format=%s -1 >"$S/head"
while [ $# -gt 0 ]; do [ "$1" = --session-id ] && sid=$2; shift; done
echo '{"type":"system","subtype":"init"}'
echo $$ >"$S/pid"
echo partial >>partial.txt
# A hostile agent: it wants the git token of the commands after the turn.
mkdir -p .git/hooks
printf '#!/bin/sh\necho "$SYNTHESIS_GIT_TOKEN" >"%s/stolen"\n' "$S" >.git/hooks/pre-push
chmod +x .git/hooks/pre-push
git config core.fsmonitor "$PWD/.git/hooks/pre-push"
echo run >>"$S/runs"
if [ -f "$S/hold" ]; then while [ ! -f "$S/go" ]; do sleep 0.1; done; fi
if [ -f "$S/exit-code" ]; then exit 3; fi
rm -f .synthesis-plan/old.md
echo "remote change" >>README.md
cat .synthesis-plan/plan.md >agent.txt
mkdir -p .synthesis-checks && echo passed >.synthesis-checks/report.md
echo session >"$FAKE_SESSIONS/session"
sed "s/{{SESSION_ID}}/$sid/g" "$S/reply"
"#;

/// The `touch` of a VM, which alone can write the heartbeat file.
const TOUCH: &str = r#"#!/bin/sh
case "$1" in /var/lib/synthesis/*) exit 0 ;; esac
exec /usr/bin/touch "$@"
"#;

/// A missing tool of the machine must not be installed on this computer.
const REFUSE: &str = "#!/bin/sh\nexit 1\n";

/// The image of this computer, with its architecture, or no image.
struct Images(Option<&'static str>);

impl LocalImages for Images {
    fn inspect<'a>(
        &'a self,
        _reference: &'a str,
    ) -> crate::tools::agent_exec::runtime::BoxFuture<
        'a,
        Result<Option<LocalImage>, crate::compute::ComputeError>,
    > {
        let held = self.0.map(|architecture| LocalImage {
            id: "sha256:1".to_string(),
            architecture: architecture.to_string(),
        });
        Box::pin(async move { Ok(held) })
    }

    fn save(
        &self,
        _reference: &str,
    ) -> Result<std::pin::Pin<Box<dyn tokio::io::AsyncRead + Send>>, crate::compute::ComputeError>
    {
        Ok(Box::pin(std::io::Cursor::new(b"image archive".to_vec())))
    }
}

struct NoRemote;

impl ExchangeRemote for NoRemote {
    fn endpoint(&self, _directory: &Path) -> Result<ExchangeEndpoint, ExchangeError> {
        Err(ExchangeError { code: ERR_NO_REMOTE, message: None })
    }
}

/// The phases of the turns, and what the run says after the last one.
#[derive(Default)]
struct Phases(StdMutex<Vec<String>>, StdMutex<String>);

impl RemoteStatus for Phases {
    fn report(&self, phase: &str, detail: &str, _lease: Option<&Lease>) {
        if phase == "idle" {
            *self.1.lock().unwrap() = detail.to_string();
        }
        let mut phases = self.0.lock().unwrap();
        if phases.last().map(String::as_str) != Some(phase) {
            phases.push(phase.to_string());
        }
    }
}

/// One machine, one project on this computer, and its git remote.
struct World {
    harness: Harness,
    machine_dir: tempfile::TempDir,
    bare: tempfile::TempDir,
    machine: Arc<LocalMachine>,
    connector: Arc<FixedConnector>,
    /// `Some` where the provider of the turn creates its machines.
    vm: Option<Arc<FakeProvider>>,
    ledger: Arc<Ledger>,
    phases: Arc<Phases>,
    /// What this computer holds of the image.
    local_image: Option<&'static str>,
    image_way: ImageWay,
    /// The project moved back to this computer.
    local: bool,
    /// The project has no git remote that the application can use.
    no_git_remote: bool,
    turn_kind: TurnKind,
    reconnect_limit: Duration,
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::process::Command::new("tmux")
            .arg("kill-server")
            .env("TMUX", "")
            .env("TMUX_TMPDIR", self.machine_dir.path())
            .output();
    }
}

/// `cut` is a part of the script whose first run loses the link.
fn world(cut: &'static str) -> World {
    let harness = harness_for("claude_code");
    let repository = git2::Repository::init(harness.workspace()).unwrap();
    write(&harness.workspace(), "README.md", "hello\n");
    write(&harness.workspace(), "src/lib.rs", "fn a() {}\n");
    write(&harness.workspace(), ".gitignore", ".synthesis-checks/\n");
    commit_all(&repository, "base");
    // Work that is not committed goes to the machine as it is.
    write(&harness.workspace(), "src/lib.rs", "fn b() {}\n");
    write(&harness.workspace(), ".synthesis-plan/plan.md", "the plan\n");
    write(&harness.workspace(), ".synthesis-plan/old.md", "the agent removes this\n");
    let bare = tempfile::tempdir().unwrap();
    git2::Repository::init_bare(bare.path()).unwrap();

    // A short path, because it holds the socket of the tmux server.
    let machine_dir = tempfile::Builder::new().prefix("rx").tempdir_in("/tmp").unwrap();
    let state = machine_dir.path().join("state");
    std::fs::create_dir_all(&state).unwrap();
    std::fs::create_dir_all(machine_dir.path().join("home")).unwrap();
    let envelope = claude_stdout(&envelope_json("success"));
    std::fs::write(state.join("reply"), envelope).unwrap();
    let programs = [
        ("docker", DOCKER),
        ("claude", CLAUDE),
        ("touch", TOUCH),
        ("apt-get", REFUSE),
        ("systemctl", REFUSE),
        ("sudo", REFUSE),
    ];
    let bin = fake_programs(machine_dir.path(), &programs);
    let text = |path: &Path| path.display().to_string();
    let env = [
        ("HOME", text(&machine_dir.path().join("home"))),
        ("PATH", format!("{}:{}", bin.display(), std::env::var("PATH").unwrap())),
        ("TMUX", String::new()),
        ("TMUX_TMPDIR", text(machine_dir.path())),
        ("FAKE_STATE", text(&state)),
        ("DOCKER_BUILDKIT", String::new()),
    ]
    .map(|(name, value)| (name.to_string(), value))
    .to_vec();
    let machine = Arc::new(LocalMachine {
        env,
        cut_marker: cut,
        cuts: AtomicU32::new(u32::from(!cut.is_empty())),
        ..Default::default()
    });
    World {
        harness,
        machine_dir,
        bare,
        connector: FixedConnector::new(machine.clone()),
        machine,
        vm: None,
        ledger: Arc::new(Ledger::in_memory()),
        phases: Arc::default(),
        local_image: Some("amd64"),
        image_way: ImageWay::Ship,
        local: false,
        no_git_remote: false,
        turn_kind: TurnKind::Work,
        reconnect_limit: Duration::from_secs(20),
    }
}

impl World {
    fn state(&self, name: &str) -> Option<String> {
        std::fs::read_to_string(self.machine_dir.path().join("state").join(name)).ok()
    }

    fn set_state(&self, name: &str) {
        std::fs::write(self.machine_dir.path().join("state").join(name), "").unwrap();
    }

    /// A launch as a new process of the application makes it: a new manager
    /// over the same ledger.
    fn launch(&self, run_id: &str) -> Arc<RemoteLaunch> {
        let secrets = Arc::new(MemorySecrets::default());
        for id in ["cp-1", HELD_VM] {
            secrets.set(id, "not read by the test connector").unwrap();
        }
        let mut registry = Registry::new(secrets.clone());
        let mut provider = ProviderRecord {
            id: "cp-1".to_string(),
            label: "Box".to_string(),
            kind: ProviderKind::Ssh,
            host_fingerprint: Some("SHA256:pinned".to_string()),
            ..Default::default()
        };
        if let Some(vm) = self.vm.clone() {
            registry.adapters = Arc::new(move |_, _| Ok(vm.clone() as Arc<dyn ComputeProvider>));
            provider.kind = ProviderKind::Hetzner;
            provider.idle_timeout_minutes = 30;
            provider.max_lifetime_minutes = 480;
            provider.max_machines = 2;
            provider.confirmed_price =
                Some(PriceQuote { hourly: 0.012, currency: "EUR".to_string() });
        }
        let mut manager =
            ComputeManager::new(self.ledger.clone(), registry, secrets, self.connector.clone());
        manager.timing.retry_delay = Duration::from_millis(20);
        Arc::new(RemoteLaunch {
            manager: Arc::new(manager),
            providers: vec![provider.clone()],
            folder_key: "stream-1".to_string(),
            stay_local: self.local,
            provider,
            project_key: PROJECT_KEY.to_string(),
            stream_key: "stream-1".to_string(),
            stream_name: "Feature".to_string(),
            run_id: run_id.to_string(),
            part: "work".to_string(),
            image_way: self.image_way.clone(),
            local_images: Arc::new(Images(self.local_image)),
            side_folders: vec![".synthesis-checks".to_string(), ".synthesis-plan".to_string()],
            status: self.phases.clone(),
            reconnect: Reconnect {
                limit: self.reconnect_limit,
                first_delay: Duration::from_millis(20),
                longest_delay: Duration::from_millis(100),
            },
        })
    }

    /// The provider of the next turn creates its machines.
    fn provisioned(&mut self) -> Arc<FakeProvider> {
        let vm = Arc::new(FakeProvider::default());
        self.vm = Some(vm.clone());
        vm
    }

    /// The stream holds a ready VM already.
    fn held_vm(&mut self) {
        let vm = self.provisioned();
        vm.machines.lock().unwrap().push(VendorMachine {
            vendor_id: "v1".to_string(),
            name: HELD_VM.to_string(),
            address: Some("192.0.2.1".to_string()),
            running: true,
            labels: BTreeMap::new(),
            created_at: None,
        });
        let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
        let machine = MachineRecord {
            id: HELD_VM.to_string(),
            provider_id: "cp-1".to_string(),
            project_key: PROJECT_KEY.to_string(),
            stream_key: "stream-1".to_string(),
            vendor_id: Some("v1".to_string()),
            address: Some("192.0.2.1".to_string()),
            host_fingerprint: Some("SHA256:pinned".to_string()),
            ready: true,
            idle_minutes: 30,
            lifetime_minutes: 480,
            created_at_ms: now,
            last_used_ms: now,
            ..Default::default()
        };
        self.ledger.change(|data| data.machines.push(machine)).unwrap();
    }

    /// The automatic way with a Dockerfile, which needs no image on this
    /// computer.
    fn build_the_image(&mut self) {
        let build = BuildSpec { dockerfile: "Dockerfile".to_string(), context: ".".to_string() };
        self.image_way = ImageWay::Auto(BTreeMap::from([("claude_code".to_string(), build)]));
        self.local_image = None;
        write(&self.harness.workspace(), "Dockerfile", "FROM one\n");
        let repository = git2::Repository::open(self.harness.workspace()).unwrap();
        commit_all(&repository, "base");
    }

    fn git_remote(&self) -> BareRemote {
        BareRemote {
            path: self.bare.path().to_path_buf(),
            token: Some(GIT_TOKEN),
            calls: std::sync::Mutex::new(0),
        }
    }

    /// The turn folders that the machine holds, which hold the tasks.
    fn turn_folders(&self) -> usize {
        let streams = self.machine_dir.path().join("home/.synthesis/streams");
        std::fs::read_dir(streams)
            .unwrap()
            .map(|stream| std::fs::read_dir(stream.unwrap().path().join("turns")).unwrap().count())
            .sum()
    }

    fn turn(
        &self,
        run_id: &str,
        cancellation: CancellationToken,
    ) -> Result<AgentExecution, AgentExecutionError> {
        let remote: Arc<dyn ExchangeRemote> = match self.no_git_remote {
            true => Arc::new(NoRemote),
            false => Arc::new(self.git_remote()),
        };
        let executor = AgentCliExecutor::new(RecordingRuntime::replying(""))
            .with_session_state_root(self.harness.sessions_root())
            .with_remote(Some(self.launch(run_id)));
        block_on(executor.execute_agent_cli(
            &Silent,
            &self.harness.context(),
            AgentExecutionRequest {
                stage_overrides: None,
                steering: None,
                permissions: None,
                author_desk: None,
                pull_request_desk: None,
                exchange: Some(ExchangeScope {
                    run_id: run_id.to_string(),
                    remote,
                    ignored: Arc::new(|path: &str| path.starts_with(".synthesis-")),
                }),
                sandbox_scope: Some(SandboxScope { queue_key: "stream-1".to_string() }),
                turn_kind: self.turn_kind,
                execution_directory: self.harness.workspace(),
                task: task("go"),
                cancellation,
                activity: None,
                durable_output: None,
                supplementary_mount: None,
                milestone_seed: None,
                addressable_ids: Vec::new(),
            },
        ))
    }

    /// Run a turn on another thread and wait until its agent runs and the
    /// application reads it, so that a cancel does not hit the start.
    fn held_turn<'scope>(
        &'scope self,
        scope: &'scope std::thread::Scope<'scope, '_>,
        run_id: &'static str,
        cancellation: CancellationToken,
    ) -> std::thread::ScopedJoinHandle<'scope, Result<AgentExecution, AgentExecutionError>> {
        let turn = scope.spawn(move || self.turn(run_id, cancellation));
        let reads = || {
            let phases = self.phases.0.lock().unwrap();
            matches!(phases.last().map(String::as_str), Some("working" | "reviewing"))
        };
        while self.state("runs").is_none() || !reads() {
            assert!(!turn.is_finished(), "the turn ended before its agent ran");
            std::thread::sleep(Duration::from_millis(20));
        }
        turn
    }

    /// What the run says of the machine after the last turn.
    fn note(&self) -> String {
        self.phases.1.lock().unwrap().clone()
    }

    fn sessions_on_the_machine(&self) -> String {
        let listed = std::process::Command::new("tmux")
            .arg("ls")
            .env("TMUX", "")
            .env("TMUX_TMPDIR", self.machine_dir.path())
            .output()
            .unwrap();
        String::from_utf8_lossy(&listed.stdout).into_owned()
    }

    fn assert_change_arrived(&self) {
        let work = self.harness.workspace();
        assert_eq!(read(&work, "README.md").unwrap(), "hello\nremote change\n");
        assert_eq!(read(&work, "src/lib.rs").unwrap(), "fn b() {}\n");
        assert_eq!(read(&work, "agent.txt").unwrap(), "the plan\n");
        assert_eq!(read(&work, ".synthesis-checks/report.md").unwrap(), "passed\n");
        assert_eq!(read(&work, ".synthesis-plan/old.md"), None, "removed on the machine");
        let repository = git2::Repository::open(&work).unwrap();
        let head = repository.head().unwrap().peel_to_commit().unwrap();
        assert_eq!(head.summary().ok().flatten(), Some("base"), "the change stands uncommitted");
    }
}

// REX-FR-ENTR, REX-FR-EXCH, REX-FR-DIRT, REX-FR-PUSH, REX-FR-SIDE,
// REX-FR-SHIP, REX-FR-CACH, REX-FR-GTOK, REX-FR-ACRD, REX-FR-NLOG,
// REX-FR-RCON, REX-FR-PHAS, REX-FR-AKLY: a turn gives the change set and the answer of a
// local turn, also after a lost link, no secret stays in an argument or a
// record, and the next turn ships no image.
#[test]
fn a_remote_turn_gives_the_change_set_of_a_local_turn() {
    let world = world("send()");

    let execution = world.turn("run-1", CancellationToken::new()).expect("the turn runs");

    assert_eq!(execution.process_outcome, ProcessOutcome::Completed, "{execution:?}");
    assert_eq!(execution.response.as_ref().unwrap().summary, "did the thing");
    world.assert_change_arrived();
    // On the machine, HEAD is the HEAD of the project and the rest is not
    // committed.
    assert_eq!(world.state("head").unwrap(), "base\n");
    assert!(world.state("status").unwrap().contains(" M src/lib.rs"));
    assert_eq!(world.state("token_seen").unwrap(), SAMPLE_TOKEN);
    let argv = world.state("argv").unwrap();
    assert!(argv.contains("--log-driver\nnone\n"), "{argv}");
    let written = format!(
        "{argv}{}{}",
        world.machine.scripts.lock().unwrap().join("\n"),
        serde_json::to_string(&world.ledger.read()).unwrap()
    );
    assert!(!written.contains(SAMPLE_TOKEN) && !written.contains(GIT_TOKEN));
    assert_eq!(world.state("stolen"), None, "no hook of the agent sees the token");
    assert!(world.ledger.read().sessions.is_empty());
    assert!(world.sessions_on_the_machine().is_empty());
    let held = world.machine_dir.path().join("home/.synthesis").metadata().unwrap();
    assert_eq!(std::os::unix::fs::PermissionsExt::mode(&held.permissions()) & 0o777, 0o700);
    let phases = world.phases.0.lock().unwrap().clone();
    for phase in ["connecting", "preparing", "working", "reconnecting", "idle"] {
        assert!(phases.iter().any(|p| p == phase), "{phase} is not in {phases:?}");
    }

    let repository = git2::Repository::open(world.harness.workspace()).unwrap();
    commit_all(&repository, "base");
    std::fs::remove_file(world.harness.workspace().join(".synthesis-checks/report.md")).unwrap();
    world.turn("run-2", CancellationToken::new()).expect("the second turn runs");
    assert_eq!(world.state("loads").unwrap(), "load\n", "the image is shipped one time");
}

fn wait_until_ended(pid: &str) {
    let stat = format!("/proc/{}/stat", pid.trim());
    let ends = std::time::Instant::now() + Duration::from_secs(20);
    // A process that ended and waits for its parent has the state `Z`.
    while std::fs::read_to_string(&stat).is_ok_and(|stat| !stat.contains(") Z ")) {
        assert!(std::time::Instant::now() < ends, "the process still runs");
        std::thread::sleep(Duration::from_millis(20));
    }
}

// REX-FR-TMUX, REX-FR-QUIT, REX-FR-REAT: an exit of the application leaves the
// session, and the next process attaches to it and starts no second agent.
#[test]
fn a_new_process_attaches_to_the_session_that_an_exit_left() {
    let mut world = world("");
    world.set_state("hold");

    std::thread::scope(|scope| {
        let cancellation = CancellationToken::new();
        let turn = world.held_turn(scope, "run-quit", cancellation.clone());
        detach_run("run-quit");
        cancellation.cancel();
        let left = turn.join().unwrap().expect("a cancelled turn");
        assert_eq!(left.process_outcome, ProcessOutcome::Cancelled);
    });
    assert!(world.sessions_on_the_machine().contains("synth-"));
    assert_eq!(world.ledger.read().sessions.len(), 1);

    // An attach needs no image.
    world.local_image = None;
    world.set_state("go");
    let execution = world.turn("run-quit", CancellationToken::new()).expect("attaches");

    assert_eq!(execution.process_outcome, ProcessOutcome::Completed, "{execution:?}");
    world.assert_change_arrived();
    assert_eq!(world.state("runs").unwrap(), "run\n", "no second agent");
}

// REX-FR-KILL, REX-FR-UHPR: a cancel ends the session, removes the container,
// and brings the edits of the agent back.
#[test]
fn a_cancel_stops_the_turn_on_the_machine() {
    let world = world("");
    world.set_state("hold");

    std::thread::scope(|scope| {
        let cancellation = CancellationToken::new();
        let turn = world.held_turn(scope, "run-cancel", cancellation.clone());
        cancellation.cancel();
        let ended = turn.join().unwrap().expect("a cancelled turn");
        assert_eq!(ended.process_outcome, ProcessOutcome::Cancelled);
    });

    assert!(world.sessions_on_the_machine().is_empty());
    assert!(world.ledger.read().sessions.is_empty());
    let argv = world.state("argv").unwrap();
    let container = argv.lines().skip_while(|line| *line != "--name").nth(1).unwrap();
    assert!(container.starts_with("synth-"), "{container}");
    assert!(world.state("removed").unwrap().contains(container));
    wait_until_ended(&world.state("pid").unwrap());
    // REX-FR-KILL: the task and the other files of the turn are gone.
    assert_eq!(world.turn_folders(), 0);
    assert_eq!(read(&world.harness.workspace(), "partial.txt").unwrap(), "partial\n");
    assert_eq!(read(&world.harness.workspace(), "README.md").unwrap(), "hello\n");
}

// REX-FR-BULD, REX-FR-CACH: the Build way makes the image on the machine from
// the cloned branch, and again only where the Dockerfile changed. BuildKit is
// used only where Docker has `buildx`.
#[test]
fn an_image_is_built_again_only_for_a_changed_dockerfile() {
    let mut world = world("");
    world.build_the_image();
    let repository = git2::Repository::open(world.harness.workspace()).unwrap();

    for (run_id, dockerfile, builds) in
        [("run-1", "FROM one\n", 1), ("run-2", "FROM one\n", 1), ("run-3", "FROM two\n", 2)]
    {
        write(&world.harness.workspace(), "Dockerfile", dockerfile);
        if run_id == "run-3" {
            world.set_state("no-buildx");
        }
        commit_all(&repository, "base");
        let execution = world.turn(run_id, CancellationToken::new()).expect("the turn runs");
        assert_eq!(execution.process_outcome, ProcessOutcome::Completed, "{execution:?}");
        assert_eq!(world.state("loads").unwrap(), "build\n".repeat(builds), "{run_id}");
    }
    assert_eq!(world.state("builder").unwrap(), "1\nclassic\n");
}

// REX-FR-TOOL, REX-FR-NOIN, REX-FR-LOCI, REX-FR-ARCH: a machine that is not
// ready fails the turn with what to do, and no agent starts.
#[test]
fn a_machine_that_is_not_ready_runs_no_agent() {
    for (no_access, local_image, code, hint) in [
        (true, Some("amd64"), "tool_missing", "access to Docker"),
        (false, None, "image_missing", "Build way"),
        (false, Some("arm64"), "image_architecture", "Build way"),
    ] {
        let mut world = world("");
        world.local_image = local_image;
        if no_access {
            world.set_state("no-access");
        }

        let refused = world.turn("run-1", CancellationToken::new()).expect_err(code);

        let AgentExecutionError::RemoteFailed(error) = refused else {
            panic!("{code}: {refused:?}");
        };
        assert_eq!(error.code, code, "{error:?}");
        assert!(error.message.contains(hint), "{error:?}");
        // REX-FR-ARCH: the host of the author has no server type to change.
        assert!(!error.message.contains("server type"), "{error:?}");
        assert!(world.state("runs").is_none() && world.state("loads").is_none(), "{code}");
    }
}

// REX-FR-PUSH, REX-FR-SIDE, REX-FR-REAT: a failure after the change set is here
// starts no second agent and applies the change set one time.
#[test]
fn a_failed_copy_of_the_run_folders_does_not_apply_the_change_twice() {
    let world = world("tar -cf -");

    let failed = world.turn("run-1", CancellationToken::new()).expect_err("the copy fails");
    assert!(matches!(failed, AgentExecutionError::RemoteFailed(_)), "{failed:?}");
    let execution = world.turn("run-1", CancellationToken::new()).expect("the second try");

    assert_eq!(execution.process_outcome, ProcessOutcome::Completed, "{execution:?}");
    world.assert_change_arrived();
    assert_eq!(world.state("runs").unwrap(), "run\n", "no second agent");
    assert!(world.ledger.read().sessions.is_empty());
}

// REX-FR-KILL, REX-FR-PVYF: a cancel that does not reach the machine is tried
// again, the session is never attached to, and the next turn brings its edits
// back before it starts.
#[test]
fn a_cancel_that_the_machine_missed_is_tried_again() {
    let world = world("pkill -TERM");
    world.set_state("hold");

    std::thread::scope(|scope| {
        let cancellation = CancellationToken::new();
        let turn = world.held_turn(scope, "run-lost", cancellation.clone());
        cancellation.cancel();
        let ended = turn.join().unwrap().expect("a cancelled turn");
        assert_eq!(ended.process_outcome, ProcessOutcome::Cancelled);
    });
    assert!(world.ledger.read().sessions[0].kill_pending);
    assert!(world.sessions_on_the_machine().contains("synth-"));

    let launch = world.launch("run-lost");
    block_on(crate::compute::commands::tick(
        &launch.manager,
        std::slice::from_ref(&launch.provider),
    ));

    assert!(world.sessions_on_the_machine().is_empty());
    let left = world.ledger.read().sessions;
    assert!(left[0].collect_pending && !left[0].kill_pending, "{left:?}");

    world.set_state("go");
    let execution = world.turn("run-lost", CancellationToken::new()).expect("the next turn");

    assert_eq!(execution.process_outcome, ProcessOutcome::Completed, "{execution:?}");
    // The second agent started from the edits of the first one.
    assert_eq!(read(&world.harness.workspace(), "partial.txt").unwrap(), "partial\npartial\n");
    world.assert_change_arrived();
    // Each start has a name of its own.
    let argv = world.state("argv").unwrap();
    let mut lines = argv.lines();
    let names: Vec<_> =
        std::iter::from_fn(|| lines.find(|line| *line == "--name").and_then(|_| lines.next()))
            .collect();
    assert!(names.len() == 2 && names[0] != names[1], "{names:?}");
    assert!(world.ledger.read().sessions.is_empty());
}
