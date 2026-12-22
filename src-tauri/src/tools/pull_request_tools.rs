//! The pull request tools (`specifications/tools/PRT-pull-request-tools.md`).
//!
//! Served tools (TLC-FR-OEYJ): the agent calls them over the agent MCP
//! endpoint, and the application does the work, so the agent never gets a
//! GitHub credential. A call acts as the author's GitHub App where one is
//! installed on the repository, and as the author where none is.
//!
//! This file holds the set, the order of the calls, and the log. `args` reads
//! the arguments, `work` does each operation over the [`Backend`] seam,
//! `status` reads the state of a pull request, and `live` is the backend of the
//! application.

mod args;
mod definitions;
pub(crate) mod live;
mod refusal;
mod status;
mod work;

use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};
use std::time::Instant;

use serde_json::Value;

use crate::agent_mcp::{ServedTools, ToolAnswer, ToolCall, TURN_ENDED};
use crate::agentic::SecretString;
use crate::git::pull_requests::client::GithubPullRequests;
use crate::github_publication::remotes::RemoteRepository;
use crate::log_fields;
use crate::logging::{self, Domain, Unpublished, BUFFER};
use args::Call;
use refusal::Refusal;

/// PRT-FR-KPBF: the names of the tools.
pub const CREATE_TOOL: &str = "create_pull_request";
pub const GET_TOOL: &str = "get_pull_request";
pub const COMMENTS_TOOL: &str = "read_pull_request_comments";
pub const UPDATE_TOOL: &str = "update_pull_request";
pub const COMMENT_TOOL: &str = "comment_on_pull_request";

/// PRT-FR-JWFL: which set a launch gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Full,
    Read,
}

/// PRT-FR-IHUX: what the tools of one launch are bound to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binding {
    pub project_key: String,
    /// The checkout whose repository holds the own branch.
    pub root: PathBuf,
    pub own_branch: String,
    /// `None` is the default branch of the repository.
    pub default_base: Option<String>,
    pub access: Access,
    /// PRT-FR-JOPI: a write reaches the pull request of the own branch alone.
    pub own_only: bool,
}

/// PRT-FR-ZZUX: who a call acts as.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Actor {
    /// The slug of the App.
    App(String),
    /// The login of the author's account, where it is known.
    Author(Option<String>),
}

/// The credential of one call.
pub struct Identity {
    pub actor: Actor,
    pub secret: SecretString,
}

/// What the local repository says about the own branch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BranchFacts {
    /// The own branch holds a commit that the base does not hold.
    pub ahead_of_base: bool,
    /// The own branch holds a commit that the remote does not have.
    pub unpushed: bool,
    /// The own branch is the default branch of the repository.
    pub is_default: bool,
}

/// The parts of the application that the tools use. Each error is a typed code.
pub(crate) trait Backend: Send + Sync {
    fn repository(&self, binding: &Binding) -> Result<RemoteRepository, String>;
    /// PRT-FR-ZBFK, PRT-FR-NHTW, PRT-FR-BEDD.
    fn identity(
        &self,
        binding: &Binding,
        repository: &RemoteRepository,
    ) -> Result<Identity, String>;
    fn client(&self, repository: &RemoteRepository) -> Box<dyn GithubPullRequests>;
    fn branch_facts(&self, binding: &Binding, base: &str) -> Result<BranchFacts, String>;
    /// PRT-FR-KDOU: push the own branch with the author's credentials.
    fn push(&self, binding: &Binding) -> Result<(), String>;
}

/// The desk a caller gives the executor (EAC-FR-RUZC).
#[derive(Clone)]
pub struct PullRequestDesk {
    pub binding: Binding,
    pub(crate) backend: Arc<dyn Backend>,
    /// The project context of the caller. The MCP endpoint has none, so each
    /// call takes this one (PWN-FR-CTXT).
    pub(crate) scope: Option<String>,
}

type Job = Box<dyn FnOnce() + Send>;

/// The pull request tools of one launch.
pub struct PullRequestTools {
    desk: PullRequestDesk,
    /// PRT-FR-COVU: the queue of the writes. Its thread ends after the last
    /// write, when these tools are dropped.
    writes: Mutex<Option<mpsc::Sender<Job>>>,
}

impl PullRequestTools {
    pub fn new(desk: PullRequestDesk) -> Self {
        Self { desk, writes: Mutex::new(None) }
    }

    /// Whether this set holds the tool `name`.
    pub fn serves(&self, name: &str) -> bool {
        definitions::names(self.desk.binding.access).contains(&name)
    }

    fn queue_write(&self, job: Job) {
        let mut writes = self.writes.lock().unwrap_or_else(|e| e.into_inner());
        let sender = writes.get_or_insert_with(|| {
            let (sender, jobs) = mpsc::channel::<Job>();
            crate::project_scope::context::thread_spawn(move || {
                for job in jobs {
                    // A job that panics must not end the writes after it.
                    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
                }
            });
            sender
        });
        let _ = sender.send(job);
    }

    /// PRT-FR-QWIU: the call waits, and the work runs on a thread of its own,
    /// so it ends also where nobody waits any more (PRT-FR-COVU).
    fn start(&self, call: Call) -> ToolCall {
        let (answer, waits) = tokio::sync::oneshot::channel();
        let desk = self.desk.clone();
        let writes = call.writes();
        let job: Job = Box::new(move || {
            let scope = desk.scope.clone();
            let work = || run(&desk, call);
            let _ = answer.send(crate::project_scope::context::run_captured(scope, work));
        });
        if writes {
            self.queue_write(job);
        } else {
            crate::project_scope::context::thread_spawn(job);
        }
        ToolCall::Waiting(Box::pin(async move {
            waits.await.unwrap_or_else(|_| ToolAnswer::Refused(TURN_ENDED.to_string()))
        }))
    }
}

/// One call from its start to its answer, with its two log records.
fn run(desk: &PullRequestDesk, call: Call) -> ToolAnswer {
    let started = Instant::now();
    let tool = call.tool();
    let domains = [Domain::Ai, Domain::Backend, Domain::Remote];
    logging::log_debug(
        &Unpublished,
        &BUFFER,
        &domains,
        "pull request tool started",
        log_fields! { "tool" => tool, "project_key" => &desk.binding.project_key },
    );
    let mut trace = work::Trace::default();
    let outcome = work::perform(desk, call, &mut trace);
    // PRT-FR-VXXB: names, numbers, and codes. Never a title, a body, or a
    // comment, and never the text of a refusal, which can quote GitHub.
    let mut fields = log_fields! {
        "tool" => tool,
        "project_key" => &desk.binding.project_key,
        "repository" => trace.repository,
        "acting_as" => trace.acting_as,
        "duration_ms" => u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
    };
    if let Some(number) = trace.number {
        fields.insert("number".to_string(), Value::from(number));
    }
    match outcome {
        Ok(data) => {
            fields.insert("result".to_string(), Value::from("done"));
            logging::log_info(
                &Unpublished,
                &BUFFER,
                &domains,
                "pull request tool finished",
                fields,
            );
            ToolAnswer::Data(data)
        }
        Err(Refusal { code, text }) => {
            fields.insert("error".to_string(), Value::from(code));
            logging::log_warn(&Unpublished, &BUFFER, &domains, "pull request tool refused", fields);
            ToolAnswer::Refused(text)
        }
    }
}

impl ServedTools for PullRequestTools {
    fn definitions(&self) -> Vec<Value> {
        definitions::of(self.desk.binding.access)
    }

    fn call(&self, name: &str, arguments: Value) -> Option<ToolCall> {
        match args::read(self.desk.binding.access, name, arguments)? {
            Ok(call) => Some(self.start(call)),
            Err(text) => {
                logging::log_warn(
                    &Unpublished,
                    &BUFFER,
                    &[Domain::Ai, Domain::Backend],
                    "pull request tool refused",
                    log_fields! { "tool" => name, "error" => "invalid_arguments" },
                );
                Some(ToolAnswer::Refused(text).into())
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
