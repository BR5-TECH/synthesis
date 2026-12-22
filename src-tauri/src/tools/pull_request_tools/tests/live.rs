//! The backend of the application, with a real repository and fake GitHub Apps.

use super::*;
use crate::github_apps::tests::{harness, FakeApi};
use crate::github_apps::{AppApiError, GithubApps, Installation};
use crate::github_tokens::{GithubTokenRecord, GithubTokens, SecretStore, SecretUnavailable};
use crate::tools::pull_request_tools::live::{branch_facts, LiveBackend};
use tauri::Manager;

struct OneToken;
impl SecretStore for OneToken {
    fn set(&self, _: &str, _: &str) -> Result<(), SecretUnavailable> {
        Ok(())
    }
    fn get(&self, _: &str) -> Result<Option<String>, SecretUnavailable> {
        Ok(Some("ghp_author".into()))
    }
    fn delete(&self, _: &str) -> Result<(), SecretUnavailable> {
        Ok(())
    }
}

fn repository(at: &std::path::Path, url: &str) -> git2::Repository {
    let repo = git2::Repository::init(at).unwrap();
    repo.remote("origin", url).unwrap();
    repo
}

fn commit(repo: &git2::Repository, reference: &str, parent: Option<git2::Oid>) -> git2::Oid {
    let who = git2::Signature::new("t", "t@example.com", &git2::Time::new(1, 0)).unwrap();
    let tree = repo.find_tree(repo.treebuilder(None).unwrap().write().unwrap()).unwrap();
    let parent = parent.map(|id| repo.find_commit(id).unwrap());
    let parents: Vec<_> = parent.iter().collect();
    repo.commit(None, &who, &who, reference, &tree, &parents)
        .inspect(|id| {
            repo.reference(reference, *id, true, "t").unwrap();
        })
        .unwrap()
}

fn bound(root: &std::path::Path) -> Binding {
    Binding { root: root.to_path_buf(), ..binding(Access::Full) }
}

// PRT-FR-ZBFK, PRT-FR-NHTW, PRT-FR-BEDD: the App where one is installed, the
// author where none is, and an error where the App fails.
#[test]
fn the_app_acts_where_it_is_installed_and_the_author_where_none_is() {
    let h = harness();
    h.add("42", "").unwrap();
    let token = GithubTokenRecord {
        id: "t".into(),
        label: "mine".into(),
        account_login: Some("ann".into()),
        ..Default::default()
    };
    h.store.save_github_token_registry(vec![token]).unwrap();
    let api: Arc<FakeApi> = h.api.clone();
    let clock = h.clock.clone();
    let app = tauri::test::mock_app();
    app.manage(h.store);
    app.manage(GithubApps::new(
        Box::new(h.vault.clone()),
        Box::new(api.clone()),
        Box::new(move || clock.load(std::sync::atomic::Ordering::SeqCst)),
    ));
    app.manage(GithubTokens::new(
        Box::new(OneToken),
        Box::new(crate::github_tokens::HttpGithubVerifier),
    ));
    let backend = LiveBackend { app: app.handle().clone() };
    let directory = tempfile::tempdir().unwrap();
    repository(directory.path(), "git@github.com:acme/app.git");
    let binding = bound(directory.path());
    let found = backend.repository(&binding).unwrap();
    assert_eq!((found.owner.as_str(), found.repo.as_str()), ("acme", "app"));

    held(&api.installed).insert(42, Ok(Installation { id: 1, suspended: false }));
    let identity = backend.identity(&binding, &found).unwrap();
    assert_eq!(identity.actor, Actor::App("helper".into()));
    assert_eq!(identity.secret.expose(), "ghs_42_1");

    let other = RemoteRepository { repo: "other".into(), ..found.clone() };
    held(&api.installed).clear();
    let identity = backend.identity(&binding, &other).unwrap();
    assert_eq!(identity.actor, Actor::Author(Some("ann".into())));
    assert_eq!(identity.secret.expose(), "ghp_author");

    let third = RemoteRepository { repo: "third".into(), ..found };
    held(&api.installed).insert(42, Err(AppApiError::Rejected));
    assert_eq!(backend.identity(&binding, &third).err().unwrap(), "github_app_rejected");
}

// PRT-FR-HTKJ, PRT-FR-KDOU: what the repository says about the branch.
#[test]
fn the_repository_says_what_is_new_on_the_branch() {
    let directory = tempfile::tempdir().unwrap();
    let repo = repository(directory.path(), "https://github.com/acme/app.git");
    let binding = bound(directory.path());
    assert_eq!(branch_facts(&binding, "main"), Err("unknown_branch".to_string()));
    let first = commit(&repo, "refs/remotes/origin/main", None);
    repo.reference("refs/heads/feat/one", first, true, "t").unwrap();
    repo.reference("refs/heads/main", first, true, "t").unwrap();
    let facts =
        |ahead_of_base, unpushed| Ok(BranchFacts { ahead_of_base, unpushed, is_default: false });
    assert_eq!(branch_facts(&binding, "main"), facts(false, true));
    let second = commit(&repo, "refs/heads/feat/one", Some(first));
    assert_eq!(branch_facts(&binding, "main"), facts(true, true));
    repo.reference("refs/remotes/origin/feat/one", second, true, "t").unwrap();
    assert_eq!(branch_facts(&binding, "main"), facts(true, false));
    assert_eq!(branch_facts(&binding, "not-here"), facts(true, false));
    let main = Binding { own_branch: "main".into(), ..binding };
    assert!(branch_facts(&main, "release").unwrap().is_default);
}

/// The application with an installed App and the author's token `secret`.
fn application(secret: Option<&'static str>) -> tauri::App<tauri::test::MockRuntime> {
    struct Maybe(Option<&'static str>);
    impl SecretStore for Maybe {
        fn set(&self, _: &str, _: &str) -> Result<(), SecretUnavailable> {
            Ok(())
        }
        fn get(&self, _: &str) -> Result<Option<String>, SecretUnavailable> {
            Ok(self.0.map(str::to_string))
        }
        fn delete(&self, _: &str) -> Result<(), SecretUnavailable> {
            Ok(())
        }
    }
    let h = harness();
    h.add("42", "").unwrap();
    h.install(42);
    let app = tauri::test::mock_app();
    app.manage(h.store);
    app.manage(GithubApps::new(Box::new(h.vault), Box::new(h.api), Box::new(|| 0)));
    app.manage(GithubTokens::new(
        Box::new(Maybe(secret)),
        Box::new(crate::github_tokens::HttpGithubVerifier),
    ));
    app.manage(crate::progress::ProgressRegistry::default());
    app
}

// PRT-FR-KDOU: the push uses the author's credential also where an App acts.
// The author has none here, so the push is refused before any request.
#[test]
fn the_push_never_uses_the_app() {
    let app = application(None);
    let directory = tempfile::tempdir().unwrap();
    let repo = repository(directory.path(), "https://github.com/acme/app.git");
    commit(&repo, "refs/heads/feat/one", None);
    let backend = LiveBackend { app: app.handle().clone() };
    let error = backend.push(&bound(directory.path())).unwrap_err();
    assert!(error.starts_with("github_token_missing"), "{error}");
}

// PRT-FR-KDOU: the own branch reaches the remote, and a remote branch that
// holds other work is not overwritten.
#[test]
fn the_push_sends_the_own_branch_and_never_forces() {
    let app = application(None);
    let (directory, remote) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let bare = git2::Repository::init_bare(remote.path()).unwrap();
    let repo = repository(directory.path(), remote.path().to_str().unwrap());
    let first = commit(&repo, "refs/heads/feat/one", None);
    let backend = LiveBackend { app: app.handle().clone() };
    let binding = bound(directory.path());
    backend.push(&binding).unwrap();
    let tip = || bare.refname_to_id("refs/heads/feat/one").unwrap();
    assert_eq!(tip(), first);

    let theirs = commit(&bare, "refs/heads/feat/one", Some(first));
    let who = git2::Signature::new("u", "u@example.com", &git2::Time::new(2, 0)).unwrap();
    let parent = repo.find_commit(first).unwrap();
    repo.commit(
        Some("refs/heads/feat/one"),
        &who,
        &who,
        "mine",
        &parent.tree().unwrap(),
        &[&parent],
    )
    .unwrap();
    assert!(backend.push(&binding).is_err());
    assert_eq!(tip(), theirs);
}

// GTC-FR-KDXK, PRT-FR-ZBFK: the host of an App is a GitHub host, also where no
// token names it.
#[test]
fn the_host_of_an_app_is_a_github_host() {
    let directory = tempfile::tempdir().unwrap();
    repository(directory.path(), "https://git.corp.example/acme/app.git");
    let app = tauri::test::mock_app();
    let store = crate::global_settings::GlobalSettingsStore::in_memory();
    app.manage(store);
    let backend = LiveBackend { app: app.handle().clone() };
    let find = || backend.repository(&bound(directory.path())).map(|r| r.host);
    assert_eq!(find(), Err("not_a_github_remote".to_string()));
    let record = crate::github_apps::GithubAppRecord {
        host: "git.corp.example".into(),
        ..Default::default()
    };
    app.state::<crate::global_settings::GlobalSettingsStore>()
        .save_github_app_registry(vec![record])
        .unwrap();
    assert_eq!(find(), Ok("git.corp.example".to_string()));
}
