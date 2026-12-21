//! The `acp_stdio` agent of a scoped turn in the scope's VM (EAP-FR-KGSE,
//! EAP-FR-QJIB, EAP-FR-JHGK, EAC-FR-QYBJ). The VM is the in-process double of
//! the sandbox seam, so no test needs virtualisation or an image.

use std::sync::atomic::Ordering;

use super::super::exec::ExecCommand;
use super::super::sandboxed::VmStdioLauncher;
use super::*;
use crate::isolation::SandboxSettings;
use crate::logging::Unpublished;
use crate::tools::agent_exec::runtime::CancellationToken;
use crate::tools::agent_exec::sandbox::fake_stdio::ScriptedVm;
use crate::tools::agent_exec::sandbox::{
    HeldVm, SandboxLaunch, SandboxMount, SandboxPool, SandboxRuntime, SandboxSpec,
};
use crate::tools::agent_exec::TurnKind;

const VM: &str = "synthesis-test-vm";

fn settings() -> SandboxSettings {
    SandboxSettings {
        cpus: 2,
        memory_gib: 4,
        disk_gib: 16,
        block_local_network: true,
        allowed: Vec::new(),
        unsupported_reason: None,
    }
}

/// A pool on `vm`, and the scope's VM held by a launch of `image`.
struct Held {
    _dir: tempfile::TempDir,
    pool: SandboxPool,
    spec: SandboxSpec,
    held: Option<HeldVm>,
}

fn hold(vm: &Arc<ScriptedVm>, image: &str) -> Held {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let workspace = root.join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let fs = crate::fs::FsAccess::builder().allow_root(&root).build().unwrap();
    let source = workspace.to_string_lossy().into_owned();
    let s = settings();
    let spec = SandboxSpec::new(
        image.to_string(),
        "1000:1000".to_string(),
        &s,
        vec![SandboxMount { source: source.clone(), target: source, read_only: false }],
    );
    let runtime: Arc<dyn SandboxRuntime> = Arc::new(vm.clone());
    let pool = SandboxPool::new(runtime);
    let held = block_on(async {
        let launch = SandboxLaunch {
            vm: VM,
            spec: &spec,
            turn_kind: TurnKind::Work,
            settings: &s,
            exporter: None,
            built_locally: false,
            fs: &fs,
            export_root: root.join("exports"),
            gateway: None,
        };
        pool.ensure(&Unpublished, &launch, &CancellationToken::new()).await.unwrap()
    });
    Held { _dir: dir, pool, spec, held }
}

fn agent_vm() -> Arc<ScriptedVm> {
    Arc::new(ScriptedVm::new(|message| match message["method"].as_str() {
        Some("initialize") => vec![initialize_answer(&message["id"])],
        _ => Vec::new(),
    }))
}

// EAP-FR-KGSE, EAC-FR-QYBJ: a verification through the VM launcher starts the
// backend's command in the held VM with the image's entrypoint, the
// backend's variables, the working directory, and the host user; it reads
// the answer over the process's pipes, and the removal ends the agent and
// gives the scope's slot back with the VM still running.
#[test]
fn the_agent_runs_in_the_held_vm_and_its_removal_gives_the_slot_back() {
    let vm = agent_vm();
    let mut held = hold(&vm, "example/agent:1");
    let launcher =
        VmStdioLauncher::new(Unpublished, held.held.take().expect("a held VM"), "1000:1000".into());
    // The slot is held from the ensure step on.
    assert_eq!(held.pool.booted(VM), None);
    let connector = TransportConnector { launcher: Box::new(launcher) };
    let spec = StdioContainerSpec { workdir: Some("/workspace".into()), ..stdio_spec() };
    let summary = verify(&connector, &AcpEndpoint::Stdio { spec }, None).unwrap();
    assert_eq!(summary.name, "test-agent");
    let calls = vm.stdio_calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].vm, VM);
    assert_eq!(calls[0].args, ["agent", "--acp"]);
    assert!(calls[0].entrypoint, "the image's entrypoint runs the command");
    assert_eq!(calls[0].env, ["MODE=test"]);
    assert_eq!(calls[0].workdir, "/workspace");
    assert_eq!(calls[0].user, "1000:1000");
    assert_eq!(vm.kills.load(Ordering::SeqCst), 1, "the removal ends the agent");
    assert_eq!(held.pool.booted(VM), Some(held.spec.clone()), "the slot is given back");
    assert_eq!(vm.lifecycle(), [format!("boot {VM} example/agent:1")]);
}

// EAP-FR-QJIB: each line the agent writes to stderr reaches the executor.
#[test]
fn the_stderr_lines_of_the_agent_reach_the_executor() {
    let mut agent = ScriptedVm::new(|_| Vec::new());
    agent.stderr_lines = vec!["agent warming up".into(), "ready".into()];
    let vm = Arc::new(agent);
    let mut held = hold(&vm, "example/agent:1");
    let launcher = VmStdioLauncher::new(Unpublished, held.held.take().unwrap(), "1000:1000".into());
    let lines = block_on(async {
        let mut started = launcher.start(stdio_spec()).await.expect("a started agent");
        let mut stderr = started.stderr.take().expect("the stderr lines");
        let mut lines = Vec::new();
        while let Some(line) = stderr.recv().await {
            lines.push(line);
        }
        started.handle.remove().await;
        lines
    });
    assert_eq!(lines, ["agent warming up", "ready"]);
}

// EAP-FR-JHGK: a command of the agent runs in the agent's own VM, as
// `docker exec` runs it: the program first, no entrypoint, the command's
// working directory, and its variables over the backend's.
#[test]
fn a_command_of_the_agent_runs_in_the_same_vm() {
    let vm = agent_vm();
    let mut held = hold(&vm, "example/agent:1");
    let launcher = VmStdioLauncher::new(Unpublished, held.held.take().unwrap(), "1000:1000".into());
    let (output, code) = block_on(async {
        let started = launcher.start(stdio_spec()).await.expect("a started agent");
        let exec = started.exec.clone().expect("an exec seam");
        let mut process = exec
            .exec(ExecCommand {
                program: "pnpm".into(),
                args: vec!["test".into()],
                env: vec![("MODE".into(), "ci".into())],
                cwd: "/workspace/app".into(),
            })
            .await
            .unwrap();
        assert_eq!(process.environment_name.as_deref(), Some(VM));
        let mut output = Vec::new();
        while let Some(chunk) = process.output.recv().await {
            output.extend(chunk);
        }
        let code = process.exit.await.unwrap();
        started.handle.remove().await;
        (String::from_utf8(output).unwrap(), code)
    });
    assert_eq!(output, "ran pnpm test\n");
    assert_eq!(code, Some(0));
    let calls = vm.stdio_calls();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[1].vm, VM);
    assert_eq!(calls[1].args, ["pnpm", "test"]);
    assert!(!calls[1].entrypoint);
    assert_eq!(calls[1].workdir, "/workspace/app");
    assert_eq!(calls[1].env, ["MODE=ci"], "the command's variable replaces the backend's");
}

// EAP-FR-KGSE / EAP-FR-ELSH: an agent the VM cannot start is
// `image_unavailable` with the runtime's message, and the VM is stopped.
#[test]
fn an_agent_the_vm_cannot_start_is_image_unavailable() {
    let vm = agent_vm();
    *vm.start_failure.lock().unwrap() = Some("exec: agent: not found".into());
    let mut held = hold(&vm, "example/agent:1");
    let launcher = VmStdioLauncher::new(Unpublished, held.held.take().unwrap(), "1000:1000".into());
    let connector = TransportConnector { launcher: Box::new(launcher) };
    let error = verify(&connector, &AcpEndpoint::Stdio { spec: stdio_spec() }, None).unwrap_err();
    assert_eq!(error, "image_unavailable:exec: agent: not found");
    assert_eq!(vm.lifecycle(), [format!("boot {VM} example/agent:1"), format!("stop {VM}")]);
    assert_eq!(held.pool.booted(VM), None);
}

// EAP NFR (one connection per turn): the held VM serves one start; a second
// start of the same launcher is refused.
#[test]
fn a_launcher_starts_one_agent() {
    let vm = agent_vm();
    let mut held = hold(&vm, "example/agent:1");
    let launcher = VmStdioLauncher::new(Unpublished, held.held.take().unwrap(), "1000:1000".into());
    block_on(async {
        let first = launcher.start(stdio_spec()).await.expect("a started agent");
        let second = launcher.start(stdio_spec()).await.err().expect("a refused start");
        assert_eq!(
            second,
            TransportError::ImageUnavailable("the sandbox VM of the turn is not held".into())
        );
        first.handle.remove().await;
    });
}
