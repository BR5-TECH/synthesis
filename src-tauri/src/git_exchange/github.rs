//! The production remote of the exchange: the project's GitHub `origin`,
//! over HTTPS, with the token of GTS-FR-13 (GBX-FR-QOAP, GBX-FR-LXZE).

use std::path::Path;

use tauri::Manager;

use super::{ExchangeEndpoint, ExchangeError, ExchangeRemote, ERR_NO_REMOTE, ERR_NO_TOKEN};
use crate::agentic::SecretString;

/// GBX-FR-QOAP: the remote the exchange uses.
const ORIGIN: &str = "origin";

/// GBX-FR-QOAP, GBX-FR-WDNS: the host and the HTTPS URL with no user info of
/// a remote URL that names a GitHub repository, in either the HTTPS or the SSH
/// form. `None` for a remote of another host.
pub fn github_exchange_url(remote_url: &str, known_hosts: &[String]) -> Option<(String, String)> {
    let parsed = crate::github_publication::remotes::parse_remote_repository(remote_url)?;
    if !crate::github_tokens::is_github_host(&parsed.host, known_hosts) {
        return None;
    }
    let url = format!("https://{}/{}/{}.git", parsed.host, parsed.owner, parsed.repo);
    Some((parsed.host, url))
}

/// The remote of one project, resolved through the application's state.
pub struct GithubExchangeRemote<R: tauri::Runtime> {
    pub app: tauri::AppHandle<R>,
    pub project_key: String,
}

impl<R: tauri::Runtime> ExchangeRemote for GithubExchangeRemote<R> {
    fn endpoint(&self, directory: &Path) -> Result<ExchangeEndpoint, ExchangeError> {
        let no_remote = || ExchangeError::new(ERR_NO_REMOTE);
        let repo = git2::Repository::open(directory).map_err(|_| no_remote())?;
        let origin = repo.find_remote(ORIGIN).map_err(|_| no_remote())?;
        let store = self
            .app
            .try_state::<crate::global_settings::GlobalSettingsStore>()
            .ok_or_else(no_remote)?;
        let known = crate::github_tokens::known_github_hosts(&store);
        let (host, url) =
            github_exchange_url(origin.url().unwrap_or_default(), &known).ok_or_else(no_remote)?;
        let tokens = self
            .app
            .try_state::<crate::github_tokens::GithubTokens>()
            .ok_or_else(|| ExchangeError::new(ERR_NO_TOKEN))?;
        let secret = crate::github_tokens::resolve_github_token_secret(
            &store,
            &tokens,
            &self.project_key,
            &host,
        )
        .map_err(|_| ExchangeError::new(ERR_NO_TOKEN))?;
        Ok(ExchangeEndpoint {
            transfer_url: url.clone(),
            repository_url: url,
            token: Some(SecretString::new(secret)),
        })
    }
}
