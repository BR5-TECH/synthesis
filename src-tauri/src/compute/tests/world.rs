//! The machine manager over the second provider, a scripted shell and a clock
//! that a test moves.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::{FakeProvider, FixedConnector, MemorySecrets};
use crate::compute::ledger::{Ledger, SessionRecord};
use crate::compute::manager::{ComputeManager, Request, Timing};
use crate::compute::provider::{ComputeProvider, PriceQuote};
use crate::compute::registry::{ProviderKind, ProviderRecord, Registry};
use crate::compute::shell::{Input, OutputSink, RemoteShell, ShellFuture, Tunnel};
use crate::compute::{keys, ComputeError};

/// A shell that runs nothing: it records each script and answers as a new VM
/// does.
#[derive(Default)]
pub(super) struct Scripted {
    pub(super) scripts: Mutex<Vec<String>>,
    /// The bytes that went to the standard input of each script.
    pub(super) inputs: Mutex<Vec<String>>,
    /// A script with the marker gives this output and this exit status.
    pub(super) answers: Mutex<Vec<(&'static str, &'static str, u32)>>,
}

impl RemoteShell for Scripted {
    fn run<'a>(
        &'a self,
        script: &'a str,
        input: Input,
        sink: &'a mut dyn OutputSink,
    ) -> ShellFuture<'a, Result<u32, ComputeError>> {
        Box::pin(async move {
            let input = match input {
                Input::Bytes(bytes) => String::from_utf8(bytes).unwrap(),
                _ => String::new(),
            };
            self.inputs.lock().unwrap().push(input);
            self.scripts.lock().unwrap().push(script.to_string());
            if script.contains("ssh-keygen") {
                sink.stdout(keys::generate("rotated").unwrap().public.as_bytes());
            }
            let answers = self.answers.lock().unwrap();
            let Some((_, text, status)) = answers.iter().find(|(m, ..)| script.contains(m)) else {
                return Ok(0);
            };
            sink.stdout(text.as_bytes());
            // A script that fails says why on its error stream.
            if *status != 0 {
                sink.stderr(text.as_bytes());
            }
            Ok(*status)
        })
    }

    fn reverse_tunnel<'a>(
        &'a self,
        local_port: u16,
        _preferred: Option<u16>,
    ) -> ShellFuture<'a, Result<Tunnel, ComputeError>> {
        Box::pin(async move { Ok(Tunnel { remote_port: local_port }) })
    }
}

pub(super) static CLOCK: AtomicU64 = AtomicU64::new(1_000_000);

fn test_now() -> u64 {
    CLOCK.load(Ordering::SeqCst)
}

pub(super) const MINUTE: u64 = 60_000;

pub(super) struct World {
    pub(super) manager: ComputeManager,
    pub(super) provider: Arc<FakeProvider>,
    pub(super) connector: Arc<FixedConnector>,
    pub(super) shell: Arc<Scripted>,
    pub(super) machine_secrets: Arc<MemorySecrets>,
}

pub(super) fn world() -> World {
    world_over(Ledger::in_memory())
}

pub(super) fn world_over(ledger: Ledger) -> World {
    let ledger = Arc::new(ledger);
    let provider = Arc::new(FakeProvider::default());
    *provider.ledger.lock().unwrap() = Some(ledger.clone());
    let shell = Arc::new(Scripted::default());
    let connector = FixedConnector::new(shell.clone());
    let machine_secrets = Arc::new(MemorySecrets::default());
    let mut registry = Registry::new(Arc::new(MemorySecrets::default()));
    let adapter = provider.clone();
    registry.adapters = Arc::new(move |_, _| Ok(adapter.clone() as Arc<dyn ComputeProvider>));
    let mut manager =
        ComputeManager::new(ledger, registry, machine_secrets.clone(), connector.clone());
    manager.timing = Timing {
        ready_limit: Duration::from_secs(5),
        ssh_limit: Duration::from_millis(50),
        stop_limit: Duration::from_millis(5),
        retry_delay: Duration::from_millis(1),
        connect_try: Duration::from_secs(5),
        connect_pause: Duration::from_millis(1),
    };
    manager.now_ms = test_now;
    World { manager, provider, connector, shell, machine_secrets }
}

pub(super) fn record() -> ProviderRecord {
    ProviderRecord {
        id: "cp-1".to_string(),
        label: "Fake".to_string(),
        kind: ProviderKind::Hetzner,
        server_type: "cx33".to_string(),
        idle_timeout_minutes: 30,
        max_lifetime_minutes: 480,
        max_machines: 2,
        confirmed_price: Some(PriceQuote { hourly: 0.012, currency: "EUR".to_string() }),
        ..Default::default()
    }
}

pub(super) async fn acquire(
    world: &World,
    provider: &ProviderRecord,
    stream: &str,
) -> Result<crate::compute::manager::Lease, ComputeError> {
    world
        .manager
        .acquire(&Request {
            provider,
            project_key: "/work/widgets",
            stream_key: stream,
            stream_name: "Feature",
            cancelled: &|| false,
            phase: &|_, _| {},
        })
        .await
}

/// A turn session of work that started on a machine and is not read.
pub(super) fn unread(machine_id: &str) -> SessionRecord {
    SessionRecord {
        project_key: "/work/widgets".to_string(),
        provider_id: "cp-1".to_string(),
        machine_id: machine_id.to_string(),
        session: "synth-1".to_string(),
        started: true,
        work: true,
        ..Default::default()
    }
}
