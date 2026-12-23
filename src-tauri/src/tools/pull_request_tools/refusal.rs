//! The refusals of the tools (PRT-FR-TLUW): a code for the log, and a sentence
//! for the agent.

use super::Actor;
use crate::git::pull_requests::client::{GithubFailure, GithubWriteFailure};
use crate::git::pull_requests::{ERR_GITHUB_TOKEN_REJECTED, ERR_NOT_A_GITHUB_REMOTE};
use crate::git::ERR_NO_REMOTE_CONFIGURED;
use crate::{github_apps, github_tokens};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Refusal {
    pub code: String,
    pub text: String,
}

impl Refusal {
    pub(super) fn new(code: &str, text: impl Into<String>) -> Self {
        Self { code: code.to_string(), text: text.into() }
    }

    /// The refusal of a typed error of the application.
    pub(super) fn of_code(error: &str) -> Self {
        if let Some((_, until)) =
            error.split_once(": ").filter(|_| crate::github_gate::is_limited(error))
        {
            return Self::limited_until(until);
        }
        let code = error.split(':').next().unwrap_or(error).trim();
        let text = match code {
            ERR_NO_REMOTE_CONFIGURED => "The repository has no remote, so it has no pull requests.",
            ERR_NOT_A_GITHUB_REMOTE => {
                "The remote of the repository is not on GitHub, so these tools cannot work on it."
            }
            github_apps::ERR_APP_REJECTED => {
                "GitHub refused the author's GitHub App. The author must check its App ID, its private key, and the clock of the computer in the Synthesis settings."
            }
            github_apps::ERR_APP_SUSPENDED => {
                "The author's GitHub App is suspended on this repository. The author must activate it again on GitHub."
            }
            github_apps::ERR_APP_KEY_INVALID => {
                "The stored private key of the author's GitHub App cannot be used. The author must add the App again in the Synthesis settings."
            }
            github_tokens::ERR_KEYCHAIN_UNAVAILABLE => {
                "The GitHub credential could not be read from the keychain of the computer. The author must check it in the Synthesis settings."
            }
            github_tokens::ERR_TOKEN_MISSING => {
                "The author has stored no GitHub credential. They can add a token or a GitHub App in the Synthesis settings."
            }
            github_tokens::ERR_SELECTION_REQUIRED => {
                "The author has not selected which GitHub token this project uses. They can select it in the project settings."
            }
            github_tokens::ERR_HOST_MISMATCH => {
                "The GitHub token of this project belongs to another host than the remote. The author can select another token in the project settings."
            }
            _ if error.starts_with(crate::tls::ERR_TLS_UNTRUSTED) => {
                "The certificate of GitHub is not trusted on this computer. The author must look at the network settings."
            }
            _ => "GitHub could not be reached, or it gave an answer that cannot be used. Try again later.",
        };
        Self::new(code, text)
    }

    pub(super) fn of_read(failure: GithubFailure, actor: &Actor, missing: Refusal) -> Self {
        match failure {
            GithubFailure::NotFound => missing,
            GithubFailure::Rejected => Self::rejected(actor),
            GithubFailure::RateLimited(until) => Self::limited(until),
            GithubFailure::TlsUntrusted(failure) => Self::of_code(&failure.wire()),
            GithubFailure::Unreachable | GithubFailure::Unsupported => {
                Self::of_code(github_tokens::ERR_GITHUB_UNREACHABLE)
            }
        }
    }

    pub(super) fn of_write(failure: GithubWriteFailure, actor: &Actor) -> Self {
        match failure {
            GithubWriteFailure::NotFound | GithubWriteFailure::Rejected => Self::rejected(actor),
            GithubWriteFailure::RateLimited(until) => Self::limited(until),
            GithubWriteFailure::Invalid(reason) if !reason.trim().is_empty() => Self::new(
                "refused_by_github",
                format!("GitHub refused the change: {}", reason.trim()),
            ),
            GithubWriteFailure::Invalid(_) | GithubWriteFailure::Conflict => {
                Self::new("refused_by_github", "GitHub refused the change and gave no reason.")
            }
            GithubWriteFailure::TlsUntrusted(failure) => Self::of_code(&failure.wire()),
            GithubWriteFailure::Unreachable => {
                Self::new(
                    github_tokens::ERR_GITHUB_UNREACHABLE,
                    "GitHub gave no answer that can be used, so it is not known if the change was made. Read the pull request before you try again.",
                )
            }
        }
    }

    /// PRT-FR-MZPP: GitHub limits the requests until the Unix second `until`.
    fn limited(until: u64) -> Self {
        Self::limited_until(&crate::notes::format_rfc3339_utc(until as i64))
    }

    fn limited_until(time: &str) -> Self {
        Self::new(
            crate::github_gate::ERR_RATE_LIMITED,
            format!(
                "GitHub limits the requests of this application until {time}, so the call was not completed. Do not wait for it: continue your work without this call."
            ),
        )
    }

    fn rejected(actor: &Actor) -> Self {
        let text = match actor {
            Actor::App(slug) => format!(
                "GitHub did not permit this to the GitHub App {slug}. The App can lack a permission. The author can see the missing permissions in the Synthesis settings."
            ),
            Actor::Author(_) => {
                "GitHub did not permit this with the author's token. The token can lack access to this repository.".to_string()
            }
        };
        Self::new(ERR_GITHUB_TOKEN_REJECTED, text)
    }
}
