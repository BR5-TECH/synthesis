//! The stdio launch of the pool: the ensure step, a process that lives for a
//! turn, and its release (EAP-FR-KGSE, EAP-FR-QJIB, EAC-FR-DWBS, EAC-FR-KWXB,
//! EAC-FR-MIQG).

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

use super::super::fake_stdio::ScriptedVm;
use super::*;

/// An agent that answers each message with `{"echo": <method>}`.
fn echo_vm() -> Arc<ScriptedVm> {
    Arc::new(ScriptedVm::new(|message| vec![serde_json::json!({ "echo": message["method"] })]))
}

fn pool_of(vm: &Arc<ScriptedVm>) -> SandboxPool {
    let runtime: Arc<dyn SandboxRuntime> = Arc::new(vm.clone());
    SandboxPool::new(runtime)
}

fn agent_process() -> SandboxStdioProcess {
    SandboxStdioProcess {
        args: vec!["agent".into(), "--acp".into()],
        entrypoint: true,
        workdir: "/workspace".into(),
        user: OWNER.into(),
        env: vec![("MODE".into(), SecretString::new("test".into()))],
    }
}

// EAP-FR-KGSE, EAC-FR-DWBS: the ensure step boots the scope's VM and holds its
// slot; the agent starts in the VM with the image's entrypoint, talks over its
// pipes, and the slot stays held until the release gives it back.
#[test]
fn a_stdio_process_holds_the_slot_until_its_release() {
    let fx = fixture();
    let s = settings();
    let spec = spec("acp-agent:1", "/w/stdio");
    let vm = echo_vm();
    let pool = pool_of(&vm);
    block_on(async {
        let held = pool
            .ensure(&Silent, &launch(&fx, "vm-a", &spec, &s, None), &CancellationToken::new())
            .await
            .unwrap()
            .expect("a held VM");
        assert_eq!(held.vm(), "vm-a");
        let (mut pipes, running) = held.start_stdio(&Silent, agent_process()).await.unwrap();
        // The slot is held while the agent runs: no other launch reads it.
        assert_eq!(pool.booted("vm-a"), None);
        pipes.stdin.write_all(b"{\"method\":\"initialize\"}\n").await.unwrap();
        let mut lines = BufReader::new(&mut pipes.stdout).lines();
        assert_eq!(lines.next_line().await.unwrap().unwrap(), r#"{"echo":"initialize"}"#);
        running.release(&Silent).await;
    });
    assert_eq!(pool.booted("vm-a"), Some(spec.clone()));
    assert_eq!(vm.kills.load(std::sync::atomic::Ordering::SeqCst), 1);
    let calls = vm.stdio_calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].vm, "vm-a");
    assert_eq!(calls[0].args, ["agent", "--acp"]);
    assert!(calls[0].entrypoint);
    assert_eq!(calls[0].user, OWNER);
    assert_eq!(calls[0].env, ["MODE=test"]);
    // The VM outlives the turn: it is not stopped.
    assert_eq!(vm.lifecycle(), ["boot vm-a acp-agent:1"]);
}

// EAP-FR-QJIB: what the agent writes to stderr reaches its own pipe.
#[test]
fn the_stderr_of_a_stdio_process_is_its_own_pipe() {
    let fx = fixture();
    let s = settings();
    let spec = spec("acp-agent:1", "/w/stderr");
    let mut agent = ScriptedVm::new(|_| Vec::new());
    agent.stderr_lines = vec!["warming up".into()];
    let vm = Arc::new(agent);
    let pool = pool_of(&vm);
    let text = block_on(async {
        let held = pool
            .ensure(&Silent, &launch(&fx, "vm-a", &spec, &s, None), &CancellationToken::new())
            .await
            .unwrap()
            .unwrap();
        let (mut pipes, running) = held.start_stdio(&Silent, agent_process()).await.unwrap();
        let mut text = String::new();
        pipes.stderr.read_to_string(&mut text).await.unwrap();
        running.release(&Silent).await;
        text
    });
    assert_eq!(text, "warming up\n");
}

// EAC-FR-UEFI, EAC-FR-JRVY: a second stdio launch with an equal spec, after
// the first released its slot, reuses the VM.
#[test]
fn a_released_vm_is_reused_by_the_next_equal_launch() {
    let fx = fixture();
    let s = settings();
    let spec = spec("acp-agent:1", "/w/reuse-stdio");
    let vm = echo_vm();
    let pool = pool_of(&vm);
    block_on(async {
        for _ in 0..2 {
            let held = pool
                .ensure(&Silent, &launch(&fx, "vm-a", &spec, &s, None), &CancellationToken::new())
                .await
                .unwrap()
                .unwrap();
            let (_pipes, running) = held.start_stdio(&Silent, agent_process()).await.unwrap();
            running.release(&Silent).await;
        }
    });
    assert_eq!(vm.lifecycle(), ["boot vm-a acp-agent:1", "refresh vm-a"]);
}

// EAC-FR-KWXB / EAP-FR-QJIB: a killed agent whose end the VM does not report
// within the grace has its VM stopped at the release, and the next launch of
// the scope boots a new one.
#[test]
fn an_unconfirmed_kill_stops_the_vm() {
    let fx = fixture();
    let s = settings();
    let spec = spec("acp-agent:1", "/w/unconfirmed-stdio");
    let mut agent = ScriptedVm::new(|_| Vec::new());
    agent.confirms_kill = false;
    let vm = Arc::new(agent);
    let pool = pool_of(&vm).with_stdio_kill_grace(Duration::ZERO);
    block_on(async {
        let held = pool
            .ensure(&Silent, &launch(&fx, "vm-a", &spec, &s, None), &CancellationToken::new())
            .await
            .unwrap()
            .unwrap();
        let (_pipes, running) = held.start_stdio(&Silent, agent_process()).await.unwrap();
        running.release(&Silent).await;
    });
    assert_eq!(pool.booted("vm-a"), None);
    assert_eq!(vm.lifecycle(), ["boot vm-a acp-agent:1", "stop vm-a"]);
}

// EAP-FR-KGSE: a process the VM cannot start is a runtime failure; the VM is
// not trusted again, so it is stopped and the slot is given back.
#[test]
fn a_process_that_cannot_start_stops_the_vm() {
    let fx = fixture();
    let s = settings();
    let spec = spec("acp-agent:1", "/w/refused-stdio");
    let vm = echo_vm();
    *vm.start_failure.lock().unwrap() = Some("agent: not found".into());
    let pool = pool_of(&vm);
    let error = block_on(async {
        let held = pool
            .ensure(&Silent, &launch(&fx, "vm-a", &spec, &s, None), &CancellationToken::new())
            .await
            .unwrap()
            .unwrap();
        held.start_stdio(&Silent, agent_process()).await.err().expect("a refused start")
    });
    assert_eq!(
        error,
        SandboxLaunchError::Runtime(RuntimeError::LaunchFailed("agent: not found".into()))
    );
    assert_eq!(pool.booted("vm-a"), None);
    assert_eq!(vm.lifecycle(), ["boot vm-a acp-agent:1", "stop vm-a"]);
}

// EAC-FR-MIQG: an ensure step whose run is cancelled before it starts holds
// nothing and boots nothing.
#[test]
fn a_cancelled_ensure_holds_nothing() {
    let fx = fixture();
    let s = settings();
    let spec = spec("acp-agent:1", "/w/cancelled-stdio");
    let vm = echo_vm();
    let pool = pool_of(&vm);
    let cancel = CancellationToken::new();
    cancel.cancel();
    let held = block_on(async {
        pool.ensure(&Silent, &launch(&fx, "vm-a", &spec, &s, None), &cancel).await.unwrap()
    });
    assert!(held.is_none());
    assert!(vm.lifecycle().is_empty());
    assert!(vm.stdio_calls().is_empty());
}

// EAC-FR-ZIYG: a runtime with no stdio seam refuses a stdio start with
// `LaunchFailed`.
#[test]
fn a_runtime_without_a_stdio_seam_refuses_the_start() {
    let fx = fixture();
    let s = settings();
    let spec = spec("acp-agent:1", "/w/no-seam");
    let runtime = RecordingSandbox::with_boots(Vec::new());
    let pool = SandboxPool::new(runtime.clone());
    let error = block_on(async {
        let held = pool
            .ensure(&Silent, &launch(&fx, "vm-a", &spec, &s, None), &CancellationToken::new())
            .await
            .unwrap()
            .unwrap();
        held.start_stdio(&Silent, agent_process()).await.err().expect("a refused start")
    });
    assert!(matches!(error, SandboxLaunchError::Runtime(RuntimeError::LaunchFailed(_))));
}
