//! The backend of the application for the pull request tools.

use std::path::Path;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

use tauri::Manager;

use super::{Actor, Backend, Binding, BranchFacts, Identity};
use crate::agentic::SecretString;
use crate::changes;
use crate::git::pull_requests::client::{GithubPullRequests, HttpGithubPullRequests};
use crate::git::pull_requests::locate_repository;
use crate::git::{GithubAccess, ERR_NO_REMOTE_CONFIGURED};
use crate::github_apps::{resolve_app_token, AppToken, GithubApps};
use crate::github_publication::remotes::RemoteRepository;
use crate::github_tokens::{self, GithubTokens, ERR_GITHUB_UNREACHABLE};
use crate::global_settings::GlobalSettingsStore;
use crate::logging::BUFFER;
use crate::project_scope::ProjectStores;

/// How long a push can take.
const PUSH_BOUND: Duration = Duration::from_secs(300);

pub(crate) struct LiveBackend<R: tauri::Runtime> {
    pub(crate) app: tauri::AppHandle<R>,
}

fn state<T: Send + Sync + 'static, R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
) -> Result<tauri::State<'_, T>, String> {
    app.try_state::<T>().ok_or_else(|| ERR_GITHUB_UNREACHABLE.to_string())
}

/// The repository of the primary remote of the checkout at `root`. An App can
/// be the only credential of a host, so its host counts as a GitHub host too.
pub(crate) fn repository_at<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    root: &Path,
) -> Result<RemoteRepository, String> {
    let store = state::<GlobalSettingsStore, R>(app)?;
    let apps = store.load_github_app_registry().unwrap_or_default();
    let known: Vec<String> = apps.into_iter().map(|app| app.host).collect();
    locate_repository(root, &store, &known)
}

/// PRT-FR-ZBFK, RPR-FR-OQWT: the App that acts on the repository, or `None`
/// where the author acts. A failed App is an error (PRT-FR-BEDD, RPR-FR-HVZD),
/// so the caller must not continue as the author.
pub(crate) fn acting_app<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    repository: &RemoteRepository,
) -> Result<Option<AppToken>, String> {
    let store = state::<GlobalSettingsStore, R>(app)?;
    let apps = state::<GithubApps, R>(app)?;
    let RemoteRepository { host, owner, repo } = repository;
    resolve_app_token(app, &store, &apps, host, owner, repo)
}

impl<R: tauri::Runtime> Backend for LiveBackend<R> {
    fn repository(&self, binding: &Binding) -> Result<RemoteRepository, String> {
        repository_at(&self.app, &binding.root)
    }

    fn identity(
        &self,
        binding: &Binding,
        repository: &RemoteRepository,
    ) -> Result<Identity, String> {
        // PRT-FR-BEDD: a failed App ends the call here.
        if let Some(token) = acting_app(&self.app, repository)? {
            return Ok(Identity { actor: Actor::App(token.slug), secret: token.secret });
        }
        let store = state::<GlobalSettingsStore, R>(&self.app)?;
        let tokens = state::<GithubTokens, R>(&self.app)?;
        let key = &binding.project_key;
        let host = &repository.host;
        let secret = github_tokens::resolve_github_token_secret(&store, &tokens, key, host)?;
        let login = github_tokens::resolve_github_identity(&store, key).ok().map(|i| i.login);
        Ok(Identity { actor: Actor::Author(login), secret: SecretString::new(secret) })
    }

    fn client(&self, repository: &RemoteRepository) -> Box<dyn GithubPullRequests> {
        HttpGithubPullRequests
            .for_host(&repository.host)
            .unwrap_or_else(|| Box::new(HttpGithubPullRequests))
    }

    fn branch_facts(&self, binding: &Binding, base: &str) -> Result<BranchFacts, String> {
        branch_facts(binding, base)
    }

    fn push(&self, binding: &Binding) -> Result<(), String> {
        let (report, answered) = mpsc::channel();
        let (app, binding) = (self.app.clone(), binding.clone());
        crate::project_scope::context::thread_spawn(move || {
            let _ = report.send(push_now(&app, &binding));
        });
        match answered.recv_timeout(PUSH_BOUND) {
            Ok(outcome) => outcome,
            Err(RecvTimeoutError::Timeout) => Err("push_did_not_finish".to_string()),
            Err(RecvTimeoutError::Disconnected) => Err("push_unavailable".to_string()),
        }
    }
}

/// PRT-FR-KDOU: the push primitive, which never forces. It reports nothing to
/// the Git panel, because the author did not start it.
fn push_now<R: tauri::Runtime>(app: &tauri::AppHandle<R>, binding: &Binding) -> Result<(), String> {
    let (Some(store), Some(tokens), Some(registry)) = (
        app.try_state::<GlobalSettingsStore>(),
        app.try_state::<GithubTokens>(),
        app.try_project_store::<crate::progress::ProgressRegistry>(),
    ) else {
        return Err("push_unavailable".to_string());
    };
    crate::git::push_named_branch_at(
        app,
        &BUFFER,
        &|_: &str, _: serde_json::Value| {},
        &registry,
        GithubAccess {
            root: &binding.root,
            store: &store,
            tokens: &tokens,
            project_key: &binding.project_key,
        },
        &binding.own_branch,
    )
}

/// PRT-FR-HTKJ: what the local repository knows. A base that it does not hold
/// counts as behind, so GitHub decides.
pub(super) fn branch_facts(binding: &Binding, base: &str) -> Result<BranchFacts, String> {
    let failed = |_: git2::Error| "unknown_branch".to_string();
    let repo = changes::open_repo(&binding.root)?;
    let remote =
        changes::primary_remote_name(&repo).ok_or_else(|| ERR_NO_REMOTE_CONFIGURED.to_string())?;
    let tip = |name: String| repo.refname_to_id(&name).ok();
    let own = repo.refname_to_id(&format!("refs/heads/{}", binding.own_branch)).map_err(failed)?;
    let ahead_of = |other: Option<git2::Oid>| match other {
        None => Ok(true),
        Some(other) => repo.graph_ahead_behind(own, other).map(|(ahead, _)| ahead > 0),
    };
    let base_tip =
        tip(format!("refs/remotes/{remote}/{base}")).or_else(|| tip(format!("refs/heads/{base}")));
    let pushed = tip(format!("refs/remotes/{remote}/{}", binding.own_branch));
    Ok(BranchFacts {
        ahead_of_base: ahead_of(base_tip).map_err(failed)?,
        unpushed: ahead_of(pushed).map_err(failed)?,
        is_default: changes::default_branch(&repo)? == binding.own_branch,
    })
}
