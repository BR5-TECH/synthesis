//! The Tauri commands of the terminal session module. Names match
//! `../ui/TRM-terminals.md` (TRS contract surface).

use crate::project_scope::context::JoinLogged as _;
use std::sync::Arc;

use tauri::ipc::{Channel, InvokeResponseBody};

use super::model::*;
use super::service;
use super::session::{OutputSink, SinkClosed};
use crate::log_fields;
use crate::logging::{self, Domain};

/// Logs a refused or failed call, with its code alone, and passes it on.
fn logged<T>(
    app: &crate::runtime::AppHandle,
    operation: &str,
    result: Result<T, TerminalError>,
) -> Result<T, TerminalError> {
    if let Err(error) = &result {
        logging::log_warn(
            app,
            &logging::BUFFER,
            &[Domain::Backend],
            "terminal call refused",
            log_fields! {
                "operation" => operation,
                "code" => error.code,
                "reason" => error.reason.map(|r| r.code()).unwrap_or(""),
            },
        );
    }
    result
}

/// The attached tab's channel.
struct ChannelSink {
    output: Channel<InvokeResponseBody>,
    window: String,
}

impl OutputSink for ChannelSink {
    fn send(&self, frame: Vec<u8>) -> Result<(), SinkClosed> {
        self.output.send(InvokeResponseBody::Raw(frame)).map_err(|_| SinkClosed)
    }

    fn window(&self) -> Option<&str> {
        Some(&self.window)
    }
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn list_terminal_targets(
    app: crate::runtime::AppHandle,
) -> Result<Vec<TerminalTarget>, TerminalError> {
    logged(&app, "list_targets", service::list_targets(&app))
}

/// TRS-FR-YRLA: the persistence status, read on a blocking thread, as it
/// can run a login shell and `tmux -V`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn terminal_persistence_status(
    app: crate::runtime::AppHandle,
) -> Result<super::tmux::agent::PersistenceStatus, TerminalError> {
    let source = super::tmux::source(&app);
    Ok(super::tmux::agent::persistence_status(&*source))
}

/// TRS-FR-JMUM: opens the Login Items of System Settings.
#[tauri::command]
pub async fn open_login_items(app: crate::runtime::AppHandle) -> Result<(), TerminalError> {
    let worker = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || open_login_items_now(&worker))
        .await
        .join_logged(&app, "terminals::open_login_items")
        .unwrap_or_else(|_| Err(TerminalError::new("open_failed")));
    logged(&app, "open_login_items", result)
}

fn open_login_items_now(app: &crate::runtime::AppHandle) -> Result<(), TerminalError> {
    open_login_items_with(app, super::tmux::agent::host_agent())
}

/// TRS-FR-JMUM: opens the Login Items through `agent`; with no agent, the
/// platform has no Login Items to open.
pub(super) fn open_login_items_with<S: logging::LogSink + Clone + Send + 'static>(
    sink: &S,
    agent: Option<Arc<dyn super::tmux::agent::ServerAgent>>,
) -> Result<(), TerminalError> {
    let agent = agent.ok_or_else(|| TerminalError::new("platform_unsupported"))?;
    agent.open_settings().map_err(TerminalError::new)?;
    logging::log_debug(
        sink,
        &logging::BUFFER,
        &[Domain::Backend],
        "terminal login items opened",
        log_fields! {},
    );
    Ok(())
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn list_terminals(
    app: crate::runtime::AppHandle,
) -> Result<Vec<TerminalSummary>, TerminalError> {
    logged(&app, "list", service::list(&app))
}

/// Runs off the thread the window draws from: a create can call git and tmux
/// (TRS-FR-OMYR), and neither may stop the window.
#[project_scope_macros::project_scoped]
#[tauri::command]
pub async fn create_terminal(
    app: crate::runtime::AppHandle,
    target: TargetRef,
    kind: TerminalKind,
    vendor: Option<CliVendor>,
    start_folder: Option<String>,
) -> Result<TerminalSummary, TerminalError> {
    let worker = app.clone();
    let result = crate::project_scope::context::spawn_blocking(move || {
        service::create(&worker, target, kind, vendor, start_folder)
    })
    .await
    .join_logged(&app, "terminals::create_terminal")
    .unwrap_or_else(|_| Err(TerminalError::new("start_failed")));
    logged(&app, "create", result)
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn attach_terminal(
    app: crate::runtime::AppHandle,
    window: tauri::Webview<crate::runtime::AppRuntime>,
    terminal_id: String,
    output: Channel<InvokeResponseBody>,
    after: Option<u64>,
    most: Option<usize>,
) -> Result<TerminalAttachment, TerminalError> {
    let sink = ChannelSink { output, window: window.label().to_string() };
    let wish = AttachWish { after, most };
    logged(&app, "attach", service::attach(&app, &terminal_id, Arc::new(sink), wish))
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn detach_terminal(
    app: crate::runtime::AppHandle,
    terminal_id: String,
) -> Result<(), TerminalError> {
    logged(&app, "detach", service::detach(&app, &terminal_id))
}

#[project_scope_macros::project_scoped]
#[tauri::command]
pub fn write_terminal_input(
    app: crate::runtime::AppHandle,
    terminal_id: String,
    data: String,
) -> Result<(), TerminalError> {
    logged(&app, "write_input", service::write_input(&app, &terminal_id, data.as_bytes()))
}

/// TRS-FR-ZDUI: `data` is the image in standard base64, which the IPC
/// carries in less space than an array of numbers.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn save_terminal_paste_image(
    app: crate::runtime::AppHandle,
    terminal_id: String,
    mime: String,
    data: String,
) -> Result<String, TerminalError> {
    use base64::Engine as _;
    // TRS-FR-QTAW: text that cannot hold at most 20 MiB is refused before it
    // is decoded.
    if data.len() > super::paste::MAX_IMAGE_BYTES.div_ceil(3) * 4 {
        return logged(&app, "save_paste_image", Err(TerminalError::new("input_too_large")));
    }
    let result = base64::engine::general_purpose::STANDARD
        .decode(data.as_bytes())
        .map_err(|_| TerminalError::new("unsupported_image_type"))
        .and_then(|bytes| service::save_paste_image(&app, &terminal_id, &mime, &bytes));
    logged(&app, "save_paste_image", result)
}

#[project_scope_macros::project_scoped]
#[tauri::command]
pub fn resize_terminal(
    app: crate::runtime::AppHandle,
    terminal_id: String,
    cols: u16,
    rows: u16,
) -> Result<(), TerminalError> {
    logged(&app, "resize", service::resize(&app, &terminal_id, cols, rows))
}

#[project_scope_macros::project_scoped]
#[tauri::command]
pub fn acknowledge_terminal_output(
    app: crate::runtime::AppHandle,
    terminal_id: String,
    bytes: usize,
) -> Result<(), TerminalError> {
    logged(&app, "acknowledge", service::acknowledge(&app, &terminal_id, bytes))
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn set_terminal_pinned(
    app: crate::runtime::AppHandle,
    terminal_id: String,
    pinned: bool,
) -> Result<TerminalSummary, TerminalError> {
    logged(&app, "set_pinned", service::set_pinned(&app, &terminal_id, pinned))
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn set_terminal_label(
    app: crate::runtime::AppHandle,
    terminal_id: String,
    label: String,
) -> Result<TerminalSummary, TerminalError> {
    logged(&app, "set_label", service::set_label(&app, &terminal_id, &label))
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn set_terminal_theme(
    app: crate::runtime::AppHandle,
    terminal_id: String,
    theme: Option<String>,
) -> Result<TerminalSummary, TerminalError> {
    logged(&app, "set_theme", service::set_theme(&app, &terminal_id, theme.as_deref()))
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn close_terminal(
    app: crate::runtime::AppHandle,
    terminal_id: String,
) -> Result<(), TerminalError> {
    logged(&app, "close", service::close(&app, &terminal_id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terminals::tmux::agent::{AgentStatus, JobInfo, ServerAgent};

    struct Opener(Result<(), &'static str>);

    impl ServerAgent for Opener {
        fn available(&self) -> Result<(), &'static str> {
            Ok(())
        }
        fn has_plist(&self) -> bool {
            true
        }
        fn service_available(&self) -> bool {
            true
        }
        fn status(&self) -> AgentStatus {
            AgentStatus::Enabled
        }
        fn register(&self) -> Result<(), &'static str> {
            Ok(())
        }
        fn start(&self) -> Result<(), &'static str> {
            Ok(())
        }
        fn job(&self) -> JobInfo {
            JobInfo { state: "running".into(), pid: None }
        }
        fn open_settings(&self) -> Result<(), &'static str> {
            self.0
        }
    }

    // TRS-FR-JMUM: with no agent the call is `platform_unsupported`; a failed
    // open is `open_failed`; an open succeeds otherwise.
    #[test]
    fn open_login_items_codes() {
        let sink = crate::logging::Unpublished;
        assert_eq!(open_login_items_with(&sink, None).unwrap_err().code, "platform_unsupported");
        let failing: Arc<dyn ServerAgent> = Arc::new(Opener(Err("open_failed")));
        assert_eq!(open_login_items_with(&sink, Some(failing)).unwrap_err().code, "open_failed");
        let opening: Arc<dyn ServerAgent> = Arc::new(Opener(Ok(())));
        assert!(open_login_items_with(&sink, Some(opening)).is_ok());
    }
}
