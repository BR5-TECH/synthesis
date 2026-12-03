//! The read-only checks of the Diagnostics panel (`core/DGC-diagnostics-checks.md`).
//!
//! Each provider gives one section of rows. All providers run at the same
//! time, each on a thread of its own, with a time limit. Every value passes
//! [`redact`] when a row is made, so no row can carry a secret, a project
//! path, or user content.

mod app;
pub mod commands;
mod logs;
mod terminals;

use std::sync::mpsc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::terminals::tmux::agent::ServerAgent;
use crate::terminals::tmux::TmuxSource;

/// DGC-FR-FMJG: the longest time one provider runs.
pub const PROVIDER_LIMIT: Duration = Duration::from_secs(5);

/// DGC-FR-TFLX: the longest value that the redaction keeps.
const MAX_VALUE_CHARS: usize = 120;

/// DGC-FR-LQZB: the status of one row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Ok,
    Warn,
    Fail,
    Info,
}

/// One row of a section.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DiagnosticItem {
    pub label: &'static str,
    pub value: String,
    pub status: Status,
}

impl DiagnosticItem {
    /// DGC-FR-TFLX: a row. The value passes [`redact`] here, so no row holds
    /// a value that did not pass it.
    pub fn new(label: &'static str, value: impl AsRef<str>, status: Status) -> Self {
        Self { label, value: redact(value.as_ref()), status }
    }
}

/// One section: the rows of one provider.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DiagnosticSection {
    pub id: &'static str,
    pub title: &'static str,
    pub items: Vec<DiagnosticItem>,
}

/// What the providers read. Production gives the application's tmux and
/// launch agent; a test gives fakes.
#[derive(Clone)]
pub struct Context {
    pub tmux: Arc<dyn TmuxSource>,
    pub agent: Option<Arc<dyn ServerAgent>>,
}

/// One provider: its section id, its title, and its function.
struct Provider {
    id: &'static str,
    title: &'static str,
    rows: fn(&Context) -> Vec<DiagnosticItem>,
}

/// DGC-FR-VDFD: the fixed list. A feature adds a section by adding a provider.
const PROVIDERS: [Provider; 3] = [
    Provider { id: "application", title: "Application", rows: app::rows },
    Provider { id: "terminals", title: "Terminals", rows: terminals::rows },
    Provider { id: "logs", title: "Logs", rows: logs::rows },
];

/// The home folder that [`redact`] replaces with `~`.
fn home() -> Option<String> {
    std::env::var("HOME")
        .ok()
        .map(|h| h.trim_end_matches('/').to_string())
        .filter(|h| !h.is_empty())
}

/// DGC-FR-TFLX: a path under the home folder starts with `~`. A value with a
/// character outside letters, digits, space, and `._:/~+-_`, or one longer
/// than 120 characters, becomes `redacted`.
pub fn redact(value: &str) -> String {
    redact_with(value, home().as_deref())
}

/// [`redact`] with a given home folder.
pub fn redact_with(value: &str, home: Option<&str>) -> String {
    let home = home.map(|h| h.trim_end_matches('/')).filter(|h| !h.is_empty());
    let value = match home {
        Some(home) if value == home => "~".to_string(),
        Some(home) => match value.strip_prefix(home).filter(|rest| rest.starts_with('/')) {
            Some(rest) => format!("~{rest}"),
            None => value.to_string(),
        },
        None => value.to_string(),
    };
    let allowed = |c: char| c.is_ascii_alphanumeric() || " ._:/~+-_".contains(c);
    // DGC-FR-PJXV: a URL is never a value, also where its characters pass.
    if value.chars().count() > MAX_VALUE_CHARS
        || !value.chars().all(allowed)
        || value.contains("://")
    {
        return "redacted".into();
    }
    value
}

/// DGC-FR-FMJG: the section of a provider that failed or ran past its limit.
fn failed_section(provider: &Provider, cause: &'static str) -> DiagnosticSection {
    DiagnosticSection {
        id: provider.id,
        title: provider.title,
        items: vec![DiagnosticItem::new("check", cause, Status::Fail)],
    }
}

/// DGC-FR-VDFD, DGC-FR-FMJG: runs every provider at the same time and gives
/// the sections in the order of the list. `failures` gets the id of each
/// provider that failed or ran past `limit`.
pub fn run_with(
    context: &Context,
    limit: Duration,
    failures: &mut dyn FnMut(&'static str, &'static str),
) -> Vec<DiagnosticSection> {
    run_providers(&PROVIDERS, context, limit, failures)
}

fn run_providers(
    providers: &[Provider],
    context: &Context,
    limit: Duration,
    failures: &mut dyn FnMut(&'static str, &'static str),
) -> Vec<DiagnosticSection> {
    let receivers: Vec<_> = providers
        .iter()
        .map(|provider| {
            let (tx, rx) = mpsc::channel();
            let rows = provider.rows;
            let context = context.clone();
            // A provider that panics drops its sender, which reads as a failure.
            std::thread::spawn(move || {
                let _ = tx.send(rows(&context));
            });
            rx
        })
        .collect();
    let deadline = Instant::now() + limit;
    providers
        .iter()
        .zip(receivers)
        .map(|(provider, rx)| {
            let left = deadline.saturating_duration_since(Instant::now());
            match rx.recv_timeout(left) {
                Ok(items) => DiagnosticSection { id: provider.id, title: provider.title, items },
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    failures(provider.id, "provider_timeout");
                    failed_section(provider, "provider_timeout")
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    failures(provider.id, "provider_failed");
                    failed_section(provider, "provider_failed")
                }
            }
        })
        .collect()
}

/// `yes` or `no`.
pub(crate) fn yes_no(value: bool) -> &'static str {
    if value {
        "yes"
    } else {
        "no"
    }
}

#[cfg(test)]
mod tests;
