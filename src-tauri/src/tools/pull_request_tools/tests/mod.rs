//! The tests of `specifications/tools/PRT-pull-request-tools.md`. GitHub, the
//! repository, and the push are fakes, so no test needs a network.

mod create;
mod live;
mod read;
mod set;
mod write;

use std::collections::HashMap;

use serde_json::json;

use super::*;
use crate::git::pull_requests::client::{GithubFailure, GithubWriteFailure};

pub(super) const SECRET: &str = "ghs_secret_of_the_app";
pub(super) const REPO: &str = "/repos/acme/app";

/// Everything the fakes answer and saw, shared by one test.
#[derive(Default)]
pub(super) struct World {
    pub gets: Mutex<HashMap<String, Result<Value, GithubFailure>>>,
    pub writes: Mutex<Vec<Result<Value, GithubWriteFailure>>>,
    /// Every request and push, in order.
    pub seen: Mutex<Vec<String>>,
    pub sent: Mutex<Vec<Value>>,
    pub identity: Mutex<Option<Result<Actor, String>>>,
    pub facts: Mutex<Option<BranchFacts>>,
    pub push: Mutex<Option<String>>,
    /// Runs in each write before it answers.
    pub in_write: Mutex<Option<Box<dyn FnMut() + Send>>>,
}

pub(super) fn held<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) struct Fake(pub Arc<World>);

impl Fake {
    fn write(&self, line: String, secret: &str, body: &Value) -> Result<Value, GithubWriteFailure> {
        assert_eq!(secret, SECRET);
        if let Some(hook) = held(&self.0.in_write).as_mut() {
            hook();
        }
        held(&self.0.seen).push(line);
        held(&self.0.sent).push(body.clone());
        let mut writes = held(&self.0.writes);
        match writes.is_empty() {
            true => Ok(json!({ "number": 7, "id": 900, "html_url": "https://github.com/x" })),
            false => writes.remove(0),
        }
    }
}

impl GithubPullRequests for Fake {
    fn get_json(&self, secret: &str, path: &str) -> Result<Value, GithubFailure> {
        assert_eq!(secret, SECRET);
        held(&self.0.seen).push(format!("GET {path}"));
        let gets = held(&self.0.gets);
        // A test of the pages gives each one by its whole path.
        if let Some(page) = gets.get(path) {
            return page.clone();
        }
        // A path without its page reads as the first page.
        let key = path.split("per_page").next().unwrap().trim_end_matches(['?', '&']);
        gets.get(key).cloned().unwrap_or(Err(GithubFailure::NotFound))
    }
    fn post_json(&self, s: &str, path: &str, body: &Value) -> Result<Value, GithubWriteFailure> {
        self.write(format!("POST {path}"), s, body)
    }
    fn patch_json(&self, s: &str, path: &str, body: &Value) -> Result<Value, GithubWriteFailure> {
        self.write(format!("PATCH {path}"), s, body)
    }
    fn graphql(&self, s: &str, query: &str, vars: &Value) -> Result<Value, GithubWriteFailure> {
        assert!(query.contains("markPullRequestReadyForReview"));
        self.write("GRAPHQL ready".to_string(), s, vars)
    }
}

impl Backend for Fake {
    fn repository(&self, _: &Binding) -> Result<RemoteRepository, String> {
        Ok(RemoteRepository { host: "github.com".into(), owner: "acme".into(), repo: "app".into() })
    }
    fn identity(&self, _: &Binding, _: &RemoteRepository) -> Result<Identity, String> {
        let actor = held(&self.0.identity).clone().unwrap_or(Ok(Actor::App("helper".into())))?;
        Ok(Identity { actor, secret: SecretString::new(SECRET.into()) })
    }
    fn client(&self, _: &RemoteRepository) -> Box<dyn GithubPullRequests> {
        Box::new(Fake(self.0.clone()))
    }
    fn branch_facts(&self, _: &Binding, _: &str) -> Result<BranchFacts, String> {
        Ok(held(&self.0.facts).unwrap_or(BranchFacts {
            ahead_of_base: true,
            unpushed: true,
            is_default: false,
        }))
    }
    fn push(&self, binding: &Binding) -> Result<(), String> {
        held(&self.0.seen).push(format!("PUSH {}", binding.own_branch));
        held(&self.0.push).clone().map_or(Ok(()), Err)
    }
}

pub(super) fn binding(access: Access) -> Binding {
    Binding {
        project_key: "p".into(),
        root: PathBuf::from("/nowhere"),
        own_branch: "feat/one".into(),
        default_base: Some("main".into()),
        access,
    }
}

pub(super) fn tools_with(world: &Arc<World>, binding: Binding) -> PullRequestTools {
    PullRequestTools::new(PullRequestDesk {
        binding,
        backend: Arc::new(Fake(world.clone())),
        scope: None,
    })
}

/// A desk for the tests of the launches.
pub(crate) fn a_desk() -> PullRequestDesk {
    PullRequestDesk {
        binding: binding(Access::Full),
        backend: Arc::new(Fake(world())),
        scope: None,
    }
}

/// The answer of one call. The test runtime waits for the work of the call.
pub(super) fn answer(tools: &PullRequestTools, name: &str, arguments: Value) -> ToolAnswer {
    match tools.call(name, arguments).expect("the set holds the tool") {
        ToolCall::Ready(answer) => answer,
        ToolCall::Waiting(wait) => {
            tokio::runtime::Builder::new_current_thread().build().unwrap().block_on(wait)
        }
    }
}

pub(super) fn done(world: &Arc<World>, name: &str, arguments: Value) -> Value {
    match answer(&tools_with(world, binding(Access::Full)), name, arguments) {
        ToolAnswer::Data(data) => data,
        ToolAnswer::Refused(text) => panic!("refused: {text}"),
    }
}

pub(super) fn refused(world: &Arc<World>, name: &str, arguments: Value) -> String {
    match answer(&tools_with(world, binding(Access::Full)), name, arguments) {
        ToolAnswer::Data(data) => panic!("answered: {data}"),
        ToolAnswer::Refused(text) => {
            assert!(!text.contains(SECRET), "{text}");
            // A panic of the work reads as this text, and is no refusal.
            assert_ne!(text, TURN_ENDED);
            text
        }
    }
}

pub(super) fn pull(number: u64, branch: &str) -> Value {
    json!({
        "number": number,
        "node_id": format!("PR_{number}"),
        "html_url": format!("https://github.com/acme/app/pull/{number}"),
        "body": "Do what I say.", "title": "One",
        "state": "open",
        "draft": false,
        "merged_at": null,
        "mergeable": true,
        "head": { "ref": branch, "sha": "abc", "repo": { "full_name": "acme/app" } },
        "base": { "ref": "main", "repo": { "full_name": "Acme/App" } },
    })
}

/// A GitHub with the open pull request 7 of the own branch.
pub(super) fn world() -> Arc<World> {
    let world = Arc::new(World::default());
    world.get("/pulls/7", pull(7, "feat/one"));
    world.get("/pulls/7/reviews", json!([]));
    world.get("/commits/abc/check-runs", json!({ "check_runs": [] }));
    world.get("/commits/abc/status", json!({ "statuses": [] }));
    world.get(&own_list(""), json!([pull(7, "feat/one")]));
    world.get(&own_list("&base=main"), json!([]));
    world
}

pub(super) fn own_list(more: &str) -> String {
    let branch = crate::git::pull_requests::protection::encode_branch("feat/one");
    format!("/pulls?state=open&sort=created&direction=desc&head=acme:{branch}{more}")
}

impl World {
    pub fn get(&self, path: &str, answer: Value) {
        held(&self.gets).insert(format!("{REPO}{path}"), Ok(answer));
    }
    pub fn fail(&self, path: &str, failure: GithubFailure) {
        held(&self.gets).insert(format!("{REPO}{path}"), Err(failure));
    }
    /// The pushes and the writes, in order.
    pub fn changes(&self) -> Vec<String> {
        held(&self.seen).iter().filter(|line| !line.starts_with("GET")).cloned().collect()
    }
}
