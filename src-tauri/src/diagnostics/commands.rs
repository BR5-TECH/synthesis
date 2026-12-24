//! The Tauri command of the Diagnostics panel (`core/DGC-diagnostics-checks.md`).

use std::time::Instant;

use crate::log_fields;
use crate::logging::{self, Domain, LogSink};
use crate::project_scope::context::JoinLogged as _;

use super::{run_with, Context, DiagnosticSection, PROVIDER_LIMIT};

/// DGC-FR-VDFD, DGC-FR-HBBI: runs the checks off the thread the window draws
/// from, and logs the run with no value.
#[tauri::command]
pub async fn run_diagnostics(
    app: crate::runtime::AppHandle,
) -> Result<Vec<DiagnosticSection>, String> {
    let worker = app.clone();
    tauri::async_runtime::spawn_blocking(move || run_now(&worker))
        .await
        .join_logged(&app, "diagnostics::run")
        .map_err(|_| "diagnostics_failed".to_string())
}

fn run_now(app: &crate::runtime::AppHandle) -> Vec<DiagnosticSection> {
    let context = Context {
        tmux: crate::terminals::tmux::source(app),
        agent: crate::terminals::tmux::agent::host_agent(),
    };
    run_logged(app, &context, PROVIDER_LIMIT)
}

/// DGC-FR-HBBI: runs the checks of `context` and logs the run and each
/// failed provider to `sink`, with no value.
pub fn run_logged<S: LogSink + Clone + Send + 'static>(
    sink: &S,
    context: &Context,
    limit: std::time::Duration,
) -> Vec<DiagnosticSection> {
    let started = Instant::now();
    let mut failures = |section: &'static str, cause: &'static str| {
        logging::log_warn(
            sink,
            &logging::BUFFER,
            &[Domain::Backend],
            "diagnostics check failed",
            log_fields! { "section" => section, "cause" => cause },
        );
    };
    let sections = run_with(context, limit, &mut failures);
    logging::log_info(
        sink,
        &logging::BUFFER,
        &[Domain::Backend],
        "diagnostics run",
        log_fields! {
            "sections" => sections.len(),
            "duration_ms" => started.elapsed().as_millis() as u64,
        },
    );
    sections
}
