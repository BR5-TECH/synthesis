//! The life of remote tasks against a mock A2A server: approval, the three ways
//! to wait, a restart, requests for input, a cancel, and returned files.

mod files_and_input;
mod lifecycle;

use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use serde_json::{json, Value};

use super::draft;
use super::files::Outbound;
use super::jobs::{Host, RemoteJobs, TaskRef, Timing};
use crate::agent_conversations::ConversationOrigin;
use crate::comments::DiscussionTarget;
use crate::delegation::record::{DelegatedTask, DelegatedTaskState, Delegation};
use crate::delegation::remote::RemoteCause;
use crate::remote_agents::config::{self, AgentSetting};
use crate::remote_agents::operations::NoToken;
use crate::remote_agents::tests::server::{MockServer, Reply, Request};
use crate::remote_agents::tests::world::World;
use crate::remote_agents::Approval;

/// The longest wait of a test for an event. A pass never takes it.
const PATIENCE: Duration = Duration::from_secs(30);
/// A limit that no test reaches.
const NO_LIMIT: Duration = Duration::from_secs(600);
const TOKEN: &str = "bench-TEST-TOKEN-0123456789";

fn timing() -> Timing {
    Timing {
        short_wait: Duration::from_millis(100),
        first_poll: Duration::from_millis(10),
        max_poll: Duration::from_millis(40),
        expiry: Duration::from_secs(7 * 24 * 60 * 60),
        tick: Duration::from_millis(5),
        id_wait: Duration::from_millis(50),
    }
}

/// How the mock agent is described.
#[derive(Clone, Copy)]
struct Card {
    binding: &'static str,
    streaming: bool,
}

const REST: Card = Card { binding: "HTTP+JSON", streaming: false };

/// A server whose card is at the standard path, and whose other requests go to
/// `answer`.
fn agent_server(
    card: Card,
    answer: impl Fn(&str, &Request) -> Reply + Send + Sync + 'static,
) -> MockServer {
    MockServer::start(move |base, request| {
        if request.path == "/.well-known/agent-card.json" {
            return Reply::Json(json!({
                "name": "Scribe",
                "supportedInterfaces": [{
                    "url": format!("{base}/a2a"),
                    "protocolBinding": card.binding,
                    "protocolVersion": "1.0",
                }],
                "capabilities": { "streaming": card.streaming },
                "defaultInputModes": ["text/plain"],
                "skills": [{ "id": "check", "name": "Check" }, { "id": "write", "name": "Write" }],
            }));
        }
        if request.path == "/" && request.method == "GET" {
            return Reply::Status(404);
        }
        answer(base, request)
    })
}

fn task(state: &str) -> Value {
    json!({ "id": "r1", "contextId": "c1", "status": { "state": state } })
}

fn done(text: &str) -> Value {
    let mut done = task("TASK_STATE_COMPLETED");
    done["artifacts"] = json!([{ "artifactId": "a", "parts": [{ "text": text }] }]);
    done
}

#[derive(Default)]
struct Events {
    approvals: Vec<String>,
    settled: Vec<(String, DelegatedTaskState)>,
    failures: Vec<RemoteCause>,
    not_kept: Vec<u32>,
    /// How often the trust or the token could not be read.
    unreadable: usize,
}

/// The host over the real trust and token rules of a world.
struct TestHost {
    world: Arc<World>,
    events: Mutex<Events>,
    changed: Condvar,
}

impl Host for TestHost {
    fn may_send(
        &self,
        address_id: &str,
        agent_key: &str,
        interface_url: &str,
    ) -> Result<(), NoToken> {
        self.world.context().may_send(address_id, agent_key, interface_url)
    }

    fn token(&self, address_id: &str, url: &str) -> Result<Option<String>, NoToken> {
        let token = self.world.context().token_for(address_id, url);
        if token == Err(NoToken::Unreadable) {
            self.events.lock().unwrap().unreadable += 1;
            self.changed.notify_all();
        }
        token
    }

    fn changed(&self, _record: &Delegation) {}

    fn approval_waits(&self, _record: &Delegation, task_id: &str) {
        self.events.lock().unwrap().approvals.push(task_id.to_string());
        self.changed.notify_all();
    }

    fn background_settled(&self, record: &Delegation, task_id: &str) {
        let state = record.task(task_id).map(|t| t.state).unwrap_or_default();
        self.events.lock().unwrap().settled.push((task_id.to_string(), state));
        self.changed.notify_all();
    }

    fn failed(&self, _delegation_id: &str, _task_id: &str, cause: RemoteCause) {
        self.events.lock().unwrap().failures.push(cause);
    }

    fn files_not_kept(&self, _delegation_id: &str, _task_id: &str, count: u32) {
        self.events.lock().unwrap().not_kept.push(count);
    }
}

impl TestHost {
    /// Wait for the report of a background job.
    fn settled(&self) -> (String, DelegatedTaskState) {
        let events = self.events.lock().unwrap();
        let (events, _) =
            self.changed.wait_timeout_while(events, PATIENCE, |e| e.settled.is_empty()).unwrap();
        events.settled.first().cloned().expect("a settled background job")
    }

    /// Wait until a job could not read the trust or the token.
    fn wait_for_unreadable(&self) {
        let events = self.events.lock().unwrap();
        let (events, _) =
            self.changed.wait_timeout_while(events, PATIENCE, |e| e.unreadable == 0).unwrap();
        assert!(events.unreadable > 0, "a read that failed");
    }
}

/// One project with one trusted agent, its jobs, and their host.
struct Bench {
    world: Arc<World>,
    host: Arc<TestHost>,
    jobs: RemoteJobs,
    address: String,
}

impl Bench {
    fn new(server: &MockServer, approval: Approval) -> Self {
        let world = Arc::new(World::new());
        let address = world.add(&server.url, Some(TOKEN));
        let setting = AgentSetting { enabled: true, approval };
        config::set_setting(&world.root(), &address, "Scribe/write", setting).unwrap();
        let host = Arc::new(TestHost {
            world: world.clone(),
            events: Mutex::default(),
            changed: Condvar::new(),
        });
        Self { world, host, jobs: RemoteJobs::new(timing()), address }
    }

    fn record(&self, brief: &str, files: &[Outbound]) -> Delegation {
        let offered = self.world.context().offered().unwrap();
        // The second skill of the card, so a request must name the selected one.
        let write = offered.iter().find(|o| o.agent.key == "Scribe/write").unwrap();
        let origin = ConversationOrigin {
            discussion_id: "talk".into(),
            target: DiscussionTarget::Project,
            fragment_target: None,
        };
        let task: DelegatedTask =
            draft::task(write, "d1-1".into(), "Job".into(), brief.into(), files, &origin).unwrap();
        Delegation {
            id: "d1".into(),
            discussion_id: "talk".into(),
            turn_id: "turn".into(),
            coordinator: "lead".into(),
            created_at: crate::notes::now_rfc3339(),
            tasks: vec![task],
        }
    }

    /// Store a task that was sent at `sent_at` in an earlier opening of the
    /// project, and whose remote task is `r1`.
    fn stored(&self, state: DelegatedTaskState, sent_at: &str) {
        let mut record = self.record("b", &[]);
        record.tasks[0].state = state;
        let remote = record.tasks[0].remote.as_mut().unwrap();
        remote.background = true;
        remote.messages[0].sent_at = Some(sent_at.into());
        remote.protocol.as_mut().unwrap().remote_task_id = Some("r1".into());
        crate::delegation::record::save(&self.world.store(), &record).unwrap();
    }

    /// Start one task with this brief.
    fn start(&self, brief: &str) -> TaskRef {
        let record = self.record(brief, &[]);
        self.jobs.start(self.world.store(), self.host.clone(), record, vec![Vec::new()]).unwrap();
        TaskRef::new("d1", "d1-1")
    }

    fn task(&self) -> DelegatedTask {
        self.jobs.get("d1").expect("a record").tasks[0].clone()
    }
}
