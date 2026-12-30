//! What the pull request end scenarios share (`RPR-run-pull-request.md`): a
//! scripted GitHub that records every call it receives, so a scenario needs no
//! network, no token and no remote.

use std::collections::{BTreeMap, VecDeque};

use super::*;
use crate::git::pull_requests::create::NewPullRequest;
use crate::git::{CreatedPullRequest, PullRequestDetail, PullRequestSummary};
use crate::graduation::pull_request_end::gateway::{
    PullRequestGateway, RemoteTips, Site, TestGateway, WatchAnswer,
};
use crate::graduation::{FailedCheck, PullRequestRead};

pub(super) const PUSH: &str = "push";
pub(super) const LIST: &str = "list";
pub(super) const DETAIL: &str = "detail";
pub(super) const CREATE: &str = "create";

/// One pull request the scripted GitHub knows.
#[derive(Clone)]
struct Known {
    number: u64,
    head: String,
    base: String,
    state: String,
    read_error: Option<String>,
}

/// An act that runs while one call of the scripted GitHub is made.
type During = Box<dyn FnOnce() + Send>;

/// What the scripted GitHub received and what it answers.
pub(super) struct Remote {
    calls: Mutex<Vec<String>>,
    pushed: Mutex<Vec<(String, String)>>,
    created: Mutex<Vec<(String, String, String, String)>>,
    push_error: Mutex<Option<String>>,
    list_error: Mutex<Option<String>>,
    create_script: Mutex<VecDeque<Result<u64, String>>>,
    appears_on_exists: Mutex<Option<(u64, String, String)>>,
    known: Mutex<Vec<Known>>,
    next_number: Mutex<u64>,
    /// The head of each pushed branch, as the remote holds it.
    heads: Mutex<BTreeMap<String, String>>,
    /// What the watch reads. An empty head or target tip is the real one.
    pub(super) watch: Mutex<PullRequestRead>,
    pub(super) watch_error: Mutex<Option<String>>,
    /// The number of the pull request of each read of the watch.
    pub(super) watched: Mutex<Vec<u64>>,
    pub(super) fetch_error: Mutex<Option<String>>,
    /// The logs of the failed checks, which are the last read of a preparation.
    pub(super) logs: Mutex<Result<Vec<String>, String>>,
    pub(super) unavailable: Mutex<Option<String>>,
    /// The act to run during the next call of the named kind.
    during: Mutex<Option<(&'static str, During)>>,
    /// RPR-FR-WPXG: each pull request with the ticket that it was asked to name.
    pub(super) linked: Mutex<Vec<(u64, String)>>,
    pub(super) link_error: Mutex<Option<String>>,
}

impl Default for Remote {
    fn default() -> Self {
        Self {
            calls: Default::default(),
            pushed: Default::default(),
            created: Default::default(),
            push_error: Default::default(),
            list_error: Default::default(),
            create_script: Default::default(),
            appears_on_exists: Default::default(),
            known: Default::default(),
            next_number: Default::default(),
            heads: Default::default(),
            watch: Default::default(),
            watch_error: Default::default(),
            watched: Default::default(),
            fetch_error: Default::default(),
            logs: Mutex::new(Ok(Vec::new())),
            unavailable: Default::default(),
            during: Default::default(),
            linked: Default::default(),
            link_error: Default::default(),
        }
    }
}

fn tip_of(site: &Site, branch: &str) -> Option<String> {
    let repo = git2::Repository::open(&site.root).ok()?;
    let found = repo.find_branch(branch, git2::BranchType::Local).ok()?;
    let id = found.get().peel_to_commit().ok()?.id();
    Some(id.to_string())
}

impl Remote {
    /// The head of `branch` on the remote.
    pub(super) fn head(&self, branch: &str) -> String {
        self.heads.lock().unwrap().get(branch).cloned().unwrap_or_default()
    }

    /// Move the remote head of `branch`, as a push by the author does.
    pub(super) fn set_head(&self, branch: &str, head: &str) {
        self.heads.lock().unwrap().insert(branch.to_string(), head.to_string());
    }

    /// Run `act` during the next call of `call`: `push`, `logs`, `detail` or `fetch`.
    /// A `detail` call answers the state from before `act`.
    pub(super) fn during(&self, call: &'static str, act: impl FnOnce() + Send + 'static) {
        *self.during.lock().unwrap() = Some((call, Box::new(act)));
    }

    fn run_during(&self, call: &str) {
        let act = self.during.lock().unwrap().take_if(|(named, _)| *named == call);
        if let Some((_, act)) = act {
            act();
        }
    }

    /// Every call, in order: `push`, `list`, `detail`, `create`.
    pub(super) fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }

    /// The `(branch, summary of the branch tip)` of every push.
    pub(super) fn pushed(&self) -> Vec<(String, String)> {
        self.pushed.lock().unwrap().clone()
    }

    /// The `(title, body, base, head)` of every creation.
    pub(super) fn created(&self) -> Vec<(String, String, String, String)> {
        self.created.lock().unwrap().clone()
    }

    pub(super) fn heal_push(&self) {
        *self.push_error.lock().unwrap() = None;
    }

    pub(super) fn fail_push(&self, error: &str) {
        *self.push_error.lock().unwrap() = Some(error.to_string());
    }

    pub(super) fn fail_list(&self, error: &str) {
        *self.list_error.lock().unwrap() = Some(error.to_string());
    }

    /// The next creation answers `answer`. A number answers success.
    pub(super) fn script_create(&self, answer: Result<u64, String>) {
        self.create_script.lock().unwrap().push_back(answer);
    }

    /// A pull request that stands open before the end runs.
    pub(super) fn existing(&self, number: u64, head: &str, base: &str) {
        self.known.lock().unwrap().push(Known {
            number,
            head: head.to_string(),
            base: base.to_string(),
            state: "open".to_string(),
            read_error: None,
        });
    }

    /// A creation that answers `pull_request_exists` makes this pull request
    /// appear, as GitHub does when another request made it first.
    pub(super) fn appears_when_creation_refused(&self, number: u64, head: &str, base: &str) {
        *self.appears_on_exists.lock().unwrap() =
            Some((number, head.to_string(), base.to_string()));
    }

    /// Move one pull request to `state` (`open`, `closed` or `merged`).
    pub(super) fn set_state(&self, number: u64, state: &str) {
        for known in self.known.lock().unwrap().iter_mut().filter(|k| k.number == number) {
            known.state = state.to_string();
            known.read_error = None;
        }
    }

    /// The next reads of one pull request fail with `error`.
    pub(super) fn fail_read(&self, number: u64, error: &str) {
        for known in self.known.lock().unwrap().iter_mut().filter(|k| k.number == number) {
            known.read_error = Some(error.to_string());
        }
    }

    fn note(&self, call: &str) {
        self.calls.lock().unwrap().push(call.to_string());
    }

    fn add(&self, number: u64, head: &str, base: &str) {
        self.existing(number, head, base);
    }
}

fn summary(known: &Known) -> PullRequestSummary {
    PullRequestSummary {
        number: known.number,
        title: "t".to_string(),
        state: known.state.clone(),
        is_draft: false,
        author: "a".to_string(),
        head_branch: known.head.clone(),
        base_branch: known.base.clone(),
        head_is_fork: false,
        created_at: "2026-01-01T00:00:00Z".to_string(),
        updated_at: "2026-01-01T00:00:00Z".to_string(),
    }
}

impl PullRequestGateway<Runtime> for Remote {
    fn push(
        &self,
        _app: &tauri::AppHandle<Runtime>,
        site: &Site,
        branch: &str,
    ) -> Result<(), String> {
        self.note(PUSH);
        let tip = git2::Repository::open(&site.root)
            .and_then(|repo| {
                repo.find_branch(branch, git2::BranchType::Local)?
                    .get()
                    .peel_to_commit()
                    .map(|commit| commit.summary().ok().flatten().unwrap_or_default().to_string())
            })
            .unwrap_or_default();
        self.pushed.lock().unwrap().push((branch.to_string(), tip));
        self.run_during(PUSH);
        match self.push_error.lock().unwrap().clone() {
            Some(error) => Err(error),
            None => {
                self.set_head(branch, &tip_of(site, branch).unwrap_or_default());
                Ok(())
            }
        }
    }

    fn link_issues(
        &self,
        _app: &tauri::AppHandle<Runtime>,
        _site: &Site,
        number: u64,
        issues: &[crate::git::pull_requests::link::PullRequestIssueRef],
    ) -> Result<usize, String> {
        let named = issues.iter().map(|i| format!("{}/{}#{}", i.owner, i.repository, i.number));
        self.linked.lock().unwrap().extend(named.map(|name| (number, name)));
        self.link_error.lock().unwrap().clone().map_or(Ok(0), Err)
    }

    /// The merge names a head. GitHub takes it, and the state then reads `merged`.
    fn merge(
        &self,
        _app: &tauri::AppHandle<Runtime>,
        _site: &Site,
        number: u64,
        head: &str,
    ) -> Result<(), String> {
        self.note(&format!("merge {number} at {head}"));
        self.set_state(number, "merged");
        Ok(())
    }

    fn assist_unavailable(&self, _app: &tauri::AppHandle<Runtime>, _site: &Site) -> Option<String> {
        self.unavailable.lock().unwrap().clone()
    }

    fn fetch_tips(
        &self,
        _app: &tauri::AppHandle<Runtime>,
        site: &Site,
        head: &str,
        base: &str,
    ) -> Result<RemoteTips, String> {
        if let Some(error) = self.fetch_error.lock().unwrap().clone() {
            return Err(error);
        }
        Ok(RemoteTips { head: self.head(head), base: tip_of(site, base).unwrap_or_default() })
    }

    fn fetch_branch(
        &self,
        _app: &tauri::AppHandle<Runtime>,
        site: &Site,
        branch: &str,
    ) -> Result<String, String> {
        self.run_during("fetch");
        if let Some(error) = self.fetch_error.lock().unwrap().clone() {
            return Err(error);
        }
        tip_of(site, branch).ok_or_else(|| "remote_branch_missing".to_string())
    }

    fn watch_read(
        &self,
        _app: &tauri::AppHandle<Runtime>,
        site: &Site,
        number: u64,
    ) -> Result<WatchAnswer, String> {
        self.watched.lock().unwrap().push(number);
        if let Some(error) = self.watch_error.lock().unwrap().clone() {
            return Err(error);
        }
        let known = self.known.lock().unwrap().iter().find(|k| k.number == number).cloned();
        let known = known.ok_or_else(|| "pull_request_not_found".to_string())?;
        let mut read = self.watch.lock().unwrap().clone();
        if read.head_sha.is_empty() {
            read.head_sha = self.head(&known.head);
        }
        if read.target_tip.is_empty() {
            read.target_tip = tip_of(site, &known.base).unwrap_or_default();
        }
        Ok(WatchAnswer { state: known.state, read })
    }

    fn check_logs(
        &self,
        _app: &tauri::AppHandle<Runtime>,
        _site: &Site,
        _number: u64,
        _checks: &[FailedCheck],
    ) -> Result<Vec<String>, String> {
        self.run_during("logs");
        self.logs.lock().unwrap().clone()
    }

    fn open_pull_requests(
        &self,
        _app: &tauri::AppHandle<Runtime>,
        _site: &Site,
    ) -> Result<Vec<PullRequestSummary>, String> {
        self.note(LIST);
        if let Some(error) = self.list_error.lock().unwrap().clone() {
            return Err(error);
        }
        Ok(self
            .known
            .lock()
            .unwrap()
            .iter()
            .filter(|known| known.state == "open")
            .map(summary)
            .collect())
    }

    fn pull_request(
        &self,
        _app: &tauri::AppHandle<Runtime>,
        _site: &Site,
        number: u64,
    ) -> Result<PullRequestDetail, String> {
        self.note(DETAIL);
        let known = self
            .known
            .lock()
            .unwrap()
            .iter()
            .find(|known| known.number == number)
            .cloned()
            .ok_or_else(|| crate::git::pull_requests::ERR_PULL_REQUEST_NOT_FOUND.to_string())?;
        self.run_during(DETAIL);
        if let Some(error) = known.read_error.clone() {
            return Err(error);
        }
        Ok(PullRequestDetail {
            number,
            title: "t".to_string(),
            state: known.state.clone(),
            is_draft: false,
            author: "a".to_string(),
            body: String::new(),
            url: format!("https://github.com/acme/platform/pull/{number}"),
            head_branch: known.head,
            base_branch: known.base,
            created_at: "2026-01-01T00:00:00Z".to_string(),
            updated_at: "2026-01-01T00:00:00Z".to_string(),
            closed_at: None,
            merged_at: None,
        })
    }

    fn create(
        &self,
        _app: &tauri::AppHandle<Runtime>,
        _site: &Site,
        request: &NewPullRequest<'_>,
    ) -> Result<CreatedPullRequest, String> {
        self.note(CREATE);
        self.created.lock().unwrap().push((
            request.title.to_string(),
            request.body.to_string(),
            request.base.to_string(),
            request.head.to_string(),
        ));
        let answer = self.create_script.lock().unwrap().pop_front().unwrap_or_else(|| {
            let mut next = self.next_number.lock().unwrap();
            *next += 1;
            Ok(100 + *next)
        });
        match answer {
            Ok(number) => {
                self.add(number, request.head, request.base);
                Ok(CreatedPullRequest {
                    number,
                    url: format!("https://github.com/acme/platform/pull/{number}"),
                })
            }
            Err(error) => {
                if error == crate::git::ERR_PULL_REQUEST_EXISTS {
                    if let Some((number, head, base)) =
                        self.appears_on_exists.lock().unwrap().take()
                    {
                        self.add(number, &head, &base);
                    }
                }
                Err(error)
            }
        }
    }
}

/// Bind a scripted GitHub to the fixture, so the end of a completed run reaches
/// it, and answer it.
pub(super) fn bind(fx: &Fixture) -> Arc<Remote> {
    let remote = Arc::new(Remote::default());
    let gateway: Arc<dyn PullRequestGateway<Runtime>> = remote.clone();
    fx.app.manage(TestGateway::<Runtime>(gateway));
    remote
}

/// Complete a run through the one funnel of the run's state changes, as the
/// loop does at its end. The end of the run runs inside this call.
pub(super) fn complete(fx: &Fixture, run: &GraduationRun) -> GraduationRun {
    let mut stored = fx.reload(&run.id);
    crate::graduation::transition(&fx.app, &mut stored, GraduationRunState::Completed)
        .expect("completed");
    fx.reload(&run.id)
}

/// The stream record, read again.
pub(super) fn stream_now(fx: &Fixture, stream_id: &str) -> Option<crate::streams::WorkStream> {
    crate::streams::stream_by_id(&fx.app, stream_id)
}

/// A run of `stream` that is ready to complete.
pub(super) fn ready_run(fx: &Fixture, stream: &crate::streams::WorkStream) -> GraduationRun {
    fx.enqueue(stream, "Add the empty state to the panel.")
}

/// The count of `graduation-run-changed` events of `run_id`.
pub(super) fn run_events(fx: &Fixture, run_id: &str) -> Arc<Mutex<usize>> {
    use tauri::Listener;
    let count = Arc::new(Mutex::new(0));
    let (sink, run_id) = (count.clone(), run_id.to_string());
    fx.app.listen(crate::graduation::GRADUATION_RUN_CHANGED, move |event| {
        let payload: serde_json::Value = serde_json::from_str(event.payload()).unwrap();
        if payload["runId"] == run_id.as_str() {
            *sink.lock().unwrap() += 1;
        }
    });
    count
}
