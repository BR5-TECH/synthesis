//! What the pull request end scenarios share (`RPR-run-pull-request.md`): a
//! scripted GitHub that records every call it receives, so a scenario needs no
//! network, no token and no remote.

use std::collections::VecDeque;

use super::*;
use crate::git::pull_requests::create::NewPullRequest;
use crate::git::{CreatedPullRequest, PullRequestDetail, PullRequestSummary};
use crate::graduation::pull_request_end::gateway::{PullRequestGateway, Site, TestGateway};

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

/// What the scripted GitHub received and what it answers.
#[derive(Default)]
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
}

impl Remote {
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
        match self.push_error.lock().unwrap().clone() {
            Some(error) => Err(error),
            None => Ok(()),
        }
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
