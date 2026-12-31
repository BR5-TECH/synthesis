//! Who acts for the pull request of a run (RPR-FR-OQWT, RPR-FR-HVZD,
//! RPR-FR-WJCE). GitHub and the App are fakes, so no test needs a network.

use std::sync::atomic::Ordering;
use std::sync::Mutex;

use serde_json::{json, Value};

use super::*;
use crate::git::pull_requests::client::{GithubFailure, GithubWriteFailure};
use crate::github_apps::tests::{harness, Harness};
use crate::github_apps::{AppApiError, Installation};
use crate::github_tokens::{GithubTokenRecord, GithubTokens, SecretStore, SecretUnavailable};
use crate::logging::LogBuffer;

const AUTHOR: &str = "ghp_author";

struct AuthorToken;
impl SecretStore for AuthorToken {
    fn set(&self, _: &str, _: &str) -> Result<(), SecretUnavailable> {
        Ok(())
    }
    fn get(&self, _: &str) -> Result<Option<String>, SecretUnavailable> {
        Ok(Some(AUTHOR.to_string()))
    }
    fn delete(&self, _: &str) -> Result<(), SecretUnavailable> {
        Ok(())
    }
}

/// A GitHub that notes the secret of each write. Its one pull request is open
/// into `main`.
struct Github {
    answer: Result<Value, GithubWriteFailure>,
    secrets: Mutex<Vec<String>>,
}

impl Github {
    fn new(answer: Result<Value, GithubWriteFailure>) -> Self {
        Self { answer, secrets: Mutex::default() }
    }

    fn secrets(&self) -> Vec<String> {
        self.secrets.lock().unwrap().clone()
    }
}

impl GithubPullRequests for Github {
    fn get_json(&self, _: &str, _: &str) -> Result<Value, GithubFailure> {
        Ok(json!({ "body": "", "base": { "ref": "main" }, "default_branch": "main" }))
    }
    fn post_json(&self, secret: &str, _: &str, _: &Value) -> Result<Value, GithubWriteFailure> {
        self.secrets.lock().unwrap().push(secret.to_string());
        self.answer.clone()
    }
    fn patch_json(&self, secret: &str, _: &str, _: &Value) -> Result<Value, GithubWriteFailure> {
        self.secrets.lock().unwrap().push(secret.to_string());
        self.answer.clone()
    }
}

/// An application with the App 42 of `h`, with the token of the author where
/// `with_token`, and a project whose remote is `acme/app`.
fn application(
    h: Harness,
    with_token: bool,
) -> (tauri::App<tauri::test::MockRuntime>, tempfile::TempDir, Site) {
    h.add("42", "").unwrap();
    if with_token {
        let token =
            GithubTokenRecord { id: "t".into(), label: "mine".into(), ..Default::default() };
        h.store.save_github_token_registry(vec![token]).unwrap();
    }
    let app = tauri::test::mock_app();
    app.manage(h.store);
    let clock = h.clock;
    app.manage(GithubApps::new(
        Box::new(h.vault),
        Box::new(h.api),
        Box::new(move || clock.load(Ordering::SeqCst)),
    ));
    app.manage(GithubTokens::new(
        Box::new(AuthorToken),
        Box::new(crate::github_tokens::HttpGithubVerifier),
    ));
    let directory = tempfile::tempdir().unwrap();
    let repo = git2::Repository::init(directory.path()).unwrap();
    repo.remote("origin", "git@github.com:acme/app.git").unwrap();
    let site = Site { root: directory.path().to_path_buf(), project_key: "p".into() };
    (app, directory, site)
}

fn new_pull_request() -> NewPullRequest<'static> {
    NewPullRequest { title: "One", body: "", base: "main", head: "feat/one", draft: false }
}

fn create(
    app: &tauri::App<tauri::test::MockRuntime>,
    site: &Site,
    github: &Github,
    buffer: &'static LogBuffer,
) -> Result<CreatedPullRequest, String> {
    as_app_or_author(app.handle(), site, github, |access| {
        crate::git::pull_requests::create::create_pull_request_reported(
            app.handle(),
            buffer,
            access,
            &new_pull_request(),
        )
    })
}

fn created() -> Result<Value, GithubWriteFailure> {
    Ok(json!({ "number": 7, "html_url": "https://github.com/acme/app/pull/7" }))
}

fn issue() -> PullRequestIssueRef {
    PullRequestIssueRef { owner: "acme".into(), repository: "app".into(), number: 3 }
}

// RPR-FR-OQWT, RPR-FR-HVZD: the gateway of the application writes as the App,
// and reads and merges with the token of the project. The App is suspended and
// the project has no token, so each call ends before a request.
#[test]
fn the_writes_ask_for_the_app_and_the_reads_and_the_merge_for_the_token() {
    let h = harness();
    h.api.installed.lock().unwrap().insert(42, Ok(Installation { id: 420, suspended: true }));
    let (app, _directory, site) = application(h, false);
    let app = app.handle();
    let gateway: &dyn PullRequestGateway<tauri::test::MockRuntime> = &LiveGateway;
    let (app_failed, no_token) =
        ("github_app_failed: github_app_suspended", "github_token_missing");
    for (name, error, expected) in [
        ("create", gateway.create(app, &site, &new_pull_request()).err(), app_failed),
        ("link", gateway.link_issues(app, &site, 7, &[issue()]).err(), app_failed),
        ("list", gateway.open_pull_requests(app, &site).err(), no_token),
        ("read", gateway.pull_request(app, &site, 7).err(), no_token),
        ("merge", gateway.merge(app, &site, 7, "abc").err(), no_token),
    ] {
        assert_eq!(error.as_deref(), Some(expected), "{name}");
    }
}

/// Every record of `log` as one text.
fn logged(log: &LogBuffer) -> String {
    let all = crate::logging::LogFilter::default();
    let page = log.query(&all, None, crate::logging::BUFFER_CAPACITY).unwrap();
    serde_json::to_string(&page.records).unwrap()
}

/// What the vault holds for the key of the App.
#[derive(Clone, Copy)]
enum Key {
    Good,
    Gone,
    Unreadable,
}

// RPR-FR-OQWT, RPR-FR-HVZD, RPR-FR-BWQV, GTC-FR-KDXK: the App acts where it is
// installed and the author where it is not. An App that cannot act creates
// nothing. The log names who acted, and holds no credential.
#[test]
fn the_app_creates_the_pull_request_and_the_author_only_where_no_app_is() {
    let installed = |suspended| Some(Ok(Installation { id: 420, suspended }));
    let app_failed = |code: &str| Err(format!("{ERR_APP_FAILED}: {code}"));
    for (name, installation, key, result, actor) in [
        ("installed", installed(false), Key::Good, Ok(7), Some(("ghs_42_1", "app"))),
        ("not installed", None, Key::Good, Ok(7), Some((AUTHOR, "author"))),
        ("suspended", installed(true), Key::Good, app_failed("github_app_suspended"), None),
        (
            "refused key",
            Some(Err(AppApiError::Rejected)),
            Key::Good,
            app_failed("github_app_rejected"),
            None,
        ),
        ("no key", installed(false), Key::Gone, app_failed("keychain_unavailable"), None),
        (
            "unreadable key",
            installed(false),
            Key::Unreadable,
            app_failed("github_app_key_invalid"),
            None,
        ),
        (
            "no network",
            Some(Err(AppApiError::Unreachable)),
            Key::Good,
            Err("github_unreachable".to_string()),
            None,
        ),
    ] {
        let h = harness();
        if let Some(installation) = installation {
            h.api.installed.lock().unwrap().insert(42, installation);
        }
        let vault = h.vault.clone();
        let (app, _directory, site) = application(h, true);
        for id in vault.ids() {
            match key {
                Key::Good => {}
                Key::Gone => vault.delete(&id).unwrap(),
                Key::Unreadable => vault.set(&id, "no key").unwrap(),
            }
        }
        let github = Github::new(created());
        let log: &'static LogBuffer = Box::leak(Box::new(LogBuffer::new()));
        assert_eq!(create(&app, &site, &github, log).map(|pull| pull.number), result, "{name}");
        let secrets: Vec<&str> = actor.iter().map(|(secret, _)| *secret).collect();
        assert_eq!(github.secrets(), secrets, "{name}");
        let text = logged(log);
        if let Some((_, acting_as)) = actor {
            assert!(text.contains(&format!("\"actingAs\":\"{acting_as}\"")), "{name}: {text}");
        }
        assert!(!text.contains("ghs_") && !text.contains("ghp_"), "{name}: {text}");
    }
}

// RPR-FR-HVZD, RPR-FR-WJCE: a refusal of the installation token or of a
// permission is a failure of the App, and the next call gets a new token. Any
// other refusal stays as it is, and so does a refusal of the author's token.
#[test]
fn a_refused_permission_of_the_app_is_a_failure_of_the_app_and_the_retry_gets_a_new_token() {
    let invalid = |reason: &str| GithubWriteFailure::Invalid(reason.to_string());
    let failed = |code: &str| format!("{ERR_APP_FAILED}: {code}");
    for (name, installed, failure, error, retry) in [
        ("token", true, GithubWriteFailure::Rejected, failed("github_token_rejected"), "ghs_42_2"),
        (
            "contents permission",
            true,
            invalid("not all refs are readable"),
            failed("pull_request_rejected"),
            "ghs_42_2",
        ),
        (
            "content",
            true,
            invalid("No commits between main and feat/one"),
            "pull_request_rejected: No commits between main and feat/one".to_string(),
            "ghs_42_1",
        ),
        (
            "author",
            false,
            GithubWriteFailure::Rejected,
            "github_token_rejected".to_string(),
            AUTHOR,
        ),
    ] {
        let h = harness();
        if installed {
            h.install(42);
        }
        let (app, _directory, site) = application(h, true);
        let refused = create(&app, &site, &Github::new(Err(failure)), &BUFFER);
        assert_eq!(refused.err(), Some(error), "{name}");
        let github = Github::new(created());
        assert!(create(&app, &site, &github, &BUFFER).is_ok(), "{name}");
        assert_eq!(github.secrets(), [retry], "{name}");
    }
}

// RPR-FR-OQWT, RPR-FR-WJCE: the App names the ticket, and a refused update of
// the description forgets its token as well.
#[test]
fn the_app_names_the_ticket_and_a_refusal_forgets_its_token() {
    let h = harness();
    h.install(42);
    let (app, _directory, site) = application(h, true);
    let link = |github: &Github| link_through(app.handle(), &site, github, 7, &[issue()]);
    let refusing = Github::new(Err(GithubWriteFailure::Rejected));
    assert_eq!(link(&refusing), Err(format!("{ERR_APP_FAILED}: github_token_rejected")));
    let github = Github::new(Ok(json!({})));
    assert_eq!(link(&github), Ok(0));
    assert_eq!(
        (refusing.secrets(), github.secrets()),
        (vec!["ghs_42_1".into()], vec!["ghs_42_2".into()])
    );
}
