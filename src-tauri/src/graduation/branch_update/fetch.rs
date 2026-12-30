//! The bounded fetch of an update (`RBU-run-branch-update.md` RBU-FR-GSKJ,
//! RBU-FR-PWXD, RBU-FR-OMEF).

use std::time::Duration;

use git2::Oid;

use crate::graduation::pull_request_end::gateway::{self, Site};
use crate::implementation_agents::CancellationToken;

/// RBU-FR-PWXD: the longest wait for the fetch. libgit2 cannot stop a transfer,
/// so the thread goes on, and it writes remote-tracking refs alone.
const FETCH_BOUND: Duration = Duration::from_secs(120);

/// How often the wait reads the cancellation flag.
const CANCEL_POLL: Duration = Duration::from_millis(100);

pub(super) enum Fetched {
    Tip(Oid),
    /// RBU-FR-OMEF: a typed code.
    Failed(String),
    /// A pause, a stop, or a discard ended the wait.
    Cancelled,
}

pub(super) async fn tip<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    site: Site,
    branch: String,
    cancellation: &CancellationToken,
) -> Fetched {
    let gateway = gateway::resolve(app);
    let handle = app.clone();
    let (report, answered) = tokio::sync::oneshot::channel();
    crate::project_scope::context::thread_spawn(move || {
        let _ = report.send(gateway.fetch_branch(&handle, &site, &branch));
    });
    let stopped = async {
        while !cancellation.is_cancelled() {
            tokio::time::sleep(CANCEL_POLL).await;
        }
    };
    let answer = tokio::select! {
        answer = tokio::time::timeout(FETCH_BOUND, answered) => answer,
        _ = stopped => return Fetched::Cancelled,
    };
    if cancellation.is_cancelled() {
        return Fetched::Cancelled;
    }
    match answer {
        Err(_) => Fetched::Failed("fetch_timed_out".to_string()),
        // Only a panic inside the thread ends it with no report.
        Ok(Err(_)) => Fetched::Failed("fetch_failed".to_string()),
        Ok(Ok(Err(error))) => Fetched::Failed(code(&error)),
        Ok(Ok(Ok(tip))) => Oid::from_str(&tip)
            .map(Fetched::Tip)
            .unwrap_or_else(|_| Fetched::Failed("fetch_failed".to_string())),
    }
}

/// The typed code of a fetch error. A message of Git or of the file system can
/// name a path or an address, so only a code passes.
fn code(error: &str) -> String {
    if error == crate::git::ERR_NO_REMOTE_CONFIGURED {
        return "no_remote".to_string();
    }
    let typed = !error.is_empty() && error.chars().all(|c| c.is_ascii_lowercase() || c == '_');
    if typed {
        error.to_string()
    } else {
        "fetch_failed".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::code;

    #[test]
    fn only_a_typed_code_leaves_the_fetch() {
        // RBU-FR-OMEF
        for (error, expected) in [
            (crate::git::ERR_NO_REMOTE_CONFIGURED, "no_remote"),
            ("invalid_token", "invalid_token"),
            ("remote_branch_missing", "remote_branch_missing"),
            ("failed to resolve path '/home/a/.git'", "fetch_failed"),
            ("https://token@host/x.git refused", "fetch_failed"),
        ] {
            assert_eq!(code(error), expected, "{error}");
        }
    }
}
