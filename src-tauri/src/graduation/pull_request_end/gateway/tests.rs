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

/// A GitHub that notes the secret of each write.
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
    fn get_json(&self, _: &str, path: &str) -> Result<Value, GithubFailure> {
        panic!("an unexpected read: {path}")
    }
    fn post_json(&self, secret: &str, _: &str, _: &Value) -> Result<Value, GithubWriteFailure> {
        self.secrets.lock().unwrap().push(secret.to_string());
        self.answer.clone()
    }
}

/// An application with the token of the author and the App 42 of `h`, and a
/// project whose remote is `acme/app`.
fn application(h: Harness) -> (tauri::App<tauri::test::MockRuntime>, tempfile::TempDir, Site) {
    h.add("42", "").unwrap();
    let token = GithubTokenRecord { id: "t".into(), label: "mine".into(), ..Default::default() };
    h.store.save_github_token_registry(vec![token]).unwrap();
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

fn create(
    app: &tauri::App<tauri::test::MockRuntime>,
    site: &Site,
    github: &Github,
) -> Result<CreatedPullRequest, String> {
    let request =
        NewPullRequest { title: "One", body: "", base: "main", head: "feat/one", draft: false };
    as_app_or_author(app.handle(), site, github, |access| {
        crate::git::pull_requests::create::create_pull_request_reported(
            app.handle(),
            &BUFFER,
            access,
            &request,
        )
    })
}

fn created() -> Result<Value, GithubWriteFailure> {
    Ok(json!({ "number": 7, "html_url": "https://github.com/acme/app/pull/7" }))
}

// RPR-FR-OQWT, RPR-FR-HVZD, GTC-FR-KDXK: the App acts where it is installed and
// the author where it is not. An App that cannot act creates nothing.
#[test]
fn the_app_creates_the_pull_request_and_the_author_only_where_no_app_is() {
    let installed = |suspended| Some(Ok(Installation { id: 420, suspended }));
    let app_failed = |code: &str| Err(format!("{ERR_APP_FAILED}: {code}"));
    for (name, installation, result, secrets) in [
        ("installed", installed(false), Ok(7), vec!["ghs_42_1"]),
        ("not installed", None, Ok(7), vec![AUTHOR]),
        ("suspended", installed(true), app_failed("github_app_suspended"), vec![]),
        (
            "refused key",
            Some(Err(AppApiError::Rejected)),
            app_failed("github_app_rejected"),
            vec![],
        ),
        (
            "no network",
            Some(Err(AppApiError::Unreachable)),
            Err("github_unreachable".to_string()),
            vec![],
        ),
    ] {
        let h = harness();
        if let Some(installation) = installation {
            h.api.installed.lock().unwrap().insert(42, installation);
        }
        let (app, _directory, site) = application(h);
        let github = Github::new(created());
        assert_eq!(create(&app, &site, &github).map(|pull| pull.number), result, "{name}");
        assert_eq!(github.secrets(), secrets, "{name}");
    }
}

// RPR-FR-HVZD: a key that the vault does not hold is a failure of the App.
#[test]
fn an_app_without_its_key_creates_nothing() {
    let h = harness();
    h.install(42);
    let vault = h.vault.clone();
    let (app, _directory, site) = application(h);
    for id in vault.ids() {
        vault.delete(&id).unwrap();
    }
    let github = Github::new(created());
    let error = create(&app, &site, &github).unwrap_err();
    assert_eq!(error, format!("{ERR_APP_FAILED}: keychain_unavailable"));
    assert!(github.secrets().is_empty());
}

// RPR-FR-HVZD, RPR-FR-WJCE, GAC-FR-QKTD: a refusal of the installation token or
// of a permission is a failure of the App, and the retry gets a new token. Any
// other refusal stays as it is, and so does a refusal of the author's token.
#[test]
fn a_refused_permission_of_the_app_is_a_failure_of_the_app_and_the_retry_gets_a_new_token() {
    let invalid = |reason: &str| GithubWriteFailure::Invalid(reason.to_string());
    let failed = |code: &str| format!("{ERR_APP_FAILED}: {code}");
    for (installed, failure, error, retry) in [
        (true, GithubWriteFailure::Rejected, failed("github_token_rejected"), "ghs_42_2"),
        (true, invalid("not all refs are readable"), failed("pull_request_rejected"), "ghs_42_2"),
        (
            true,
            invalid("No commits between main and feat/one"),
            "pull_request_rejected: No commits between main and feat/one".to_string(),
            "ghs_42_1",
        ),
        (false, GithubWriteFailure::Rejected, "github_token_rejected".to_string(), AUTHOR),
    ] {
        let h = harness();
        if installed {
            h.install(42);
        }
        let (app, _directory, site) = application(h);
        assert_eq!(create(&app, &site, &Github::new(Err(failure))).unwrap_err(), error);
        let github = Github::new(created());
        create(&app, &site, &github).unwrap();
        assert_eq!(github.secrets(), [retry], "{error}");
    }
}
