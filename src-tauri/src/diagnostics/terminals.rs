//! DGC-FR-ZCND, DGC-FR-MFET, DGC-FR-FYSY, DGC-FR-DWQM: the Terminals section.

use super::{yes_no, Context, DiagnosticItem, Status};
use crate::logging::{LogFilter, BUFFER};
use crate::terminals::tmux::agent::{self, AgentStatus, ServerAgent};
use crate::terminals::tmux::commands::server_probe;
use crate::terminals::tmux::{Tmux, TmuxError};

/// DGC-FR-DWQM: how many terminal tmux records the section shows.
const RECENT_RECORDS: usize = 10;

pub fn rows(context: &Context) -> Vec<DiagnosticItem> {
    let mut rows = Vec::new();
    let facts = context.tmux.describe();
    rows.push(DiagnosticItem::new(
        "tmux",
        facts.path.as_deref().unwrap_or("not_found"),
        if facts.path.is_some() { Status::Ok } else { Status::Warn },
    ));
    rows.push(DiagnosticItem::new(
        "tmux version",
        facts.version.as_deref().unwrap_or("unknown"),
        Status::Info,
    ));
    let usable_status = if facts.usable.is_ok() { Status::Ok } else { Status::Warn };
    let usable = match facts.usable {
        Ok(()) => "yes",
        Err(cause) => cause,
    };
    rows.push(DiagnosticItem::new("tmux usable", usable, usable_status));
    let tmux = context.tmux.usable();
    let server_pid = tmux.as_deref().and_then(|tmux| server_rows(tmux, &mut rows));
    let status = agent::persistence_status(&*context.tmux);
    let persistence_status = match status {
        agent::PersistenceStatus::Available => Status::Ok,
        _ => Status::Warn,
    };
    rows.push(DiagnosticItem::new("Persistence status", status.code(), persistence_status));
    if let Some(agent) = context.agent.as_deref() {
        agent_rows(agent, server_pid, &mut rows);
    }
    rows.extend(recent_records());
    rows
}

/// The rows of the server on the application socket. Returns its process id.
fn server_rows(tmux: &Tmux, rows: &mut Vec<DiagnosticItem>) -> Option<u32> {
    let answers = tmux.runner.run(&server_probe()).is_ok();
    rows.push(DiagnosticItem::new("Server answers", yes_no(answers), Status::Info));
    if !answers {
        return None;
    }
    let pid = agent::server_pid(&*tmux.runner);
    let shown =
        |value: Option<u32>| value.map(|v| v.to_string()).unwrap_or_else(|| "unknown".into());
    rows.push(DiagnosticItem::new("Server process id", shown(pid), Status::Info));
    rows.push(DiagnosticItem::new(
        "Server parent process id",
        shown(pid.and_then(parent_pid)),
        Status::Info,
    ));
    let list = ["list-sessions", "-F", "#{session_name}"].map(String::from);
    let sessions = match tmux.runner.run(&list) {
        Ok(text) => text.lines().filter(|l| !l.is_empty()).count().to_string(),
        Err(TmuxError::Status) => "0".into(),
        Err(e) => e.cause().into(),
    };
    rows.push(DiagnosticItem::new("tmux sessions", sessions, Status::Info));
    pid
}

/// DGC-FR-MFET, DGC-FR-FYSY: the rows of the launch agent.
fn agent_rows(agent: &dyn ServerAgent, server_pid: Option<u32>, rows: &mut Vec<DiagnosticItem>) {
    let plist = agent.has_plist();
    rows.push(DiagnosticItem::new(
        "Launch agent plist in bundle",
        yes_no(plist),
        if plist { Status::Ok } else { Status::Fail },
    ));
    let service = agent.service_available();
    rows.push(DiagnosticItem::new(
        "SMAppService available",
        yes_no(service),
        if service { Status::Ok } else { Status::Warn },
    ));
    let status = agent.status();
    let status_row = match status {
        AgentStatus::Enabled => Status::Ok,
        AgentStatus::RequiresApproval => Status::Warn,
        _ => Status::Info,
    };
    rows.push(DiagnosticItem::new("Launch agent status", status.code(), status_row));
    let job = agent.job();
    rows.push(DiagnosticItem::new("Launch agent job", known_state(&job.state), Status::Info));
    rows.push(DiagnosticItem::new(
        "Launch agent process id",
        job.pid.map(|p| p.to_string()).unwrap_or_else(|| "none".into()),
        Status::Info,
    ));
    if let Some(server) = server_pid {
        let from_agent = job.pid == Some(server);
        let warn = !from_agent && status == AgentStatus::Enabled;
        rows.push(DiagnosticItem::new(
            "Server from launch agent",
            yes_no(from_agent),
            if warn { Status::Warn } else { Status::Info },
        ));
    }
}

/// DGC-FR-MFET: the job state as one of its known words. The text comes from
/// `launchctl`, so any other text shows as `unknown`.
fn known_state(state: &str) -> &'static str {
    match state {
        "running" => "running",
        "not running" => "not running",
        "not_loaded" => "not_loaded",
        _ => "unknown",
    }
}

/// DGC-FR-DWQM: a cause as a code of lowercase letters, digits, `_`, and `:`,
/// or `redacted`.
fn cause_code(cause: &str) -> &str {
    let code = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == ':';
    if cause.chars().all(code) {
        cause
    } else {
        "redacted"
    }
}

/// DGC-FR-DWQM: whether a record of the log buffer is a terminal tmux record.
fn is_tmux_record(message: &str) -> bool {
    message.starts_with("terminal tmux") || message == "terminal not persistent"
}

/// DGC-FR-DWQM: the last terminal tmux records, as time and message with cause.
fn recent_records() -> Vec<DiagnosticItem> {
    let filter = LogFilter { query: Some("terminal".into()), ..LogFilter::default() };
    let Ok(page) = BUFFER.query(&filter, None, 2_000) else { return Vec::new() };
    let matching: Vec<_> = page.records.iter().filter(|r| is_tmux_record(&r.message)).collect();
    let skip = matching.len().saturating_sub(RECENT_RECORDS);
    matching
        .into_iter()
        .skip(skip)
        .map(|record| {
            let cause =
                cause_code(record.fields.get("cause").and_then(|v| v.as_str()).unwrap_or(""));
            let time = record.ts.get(11..19).unwrap_or("");
            let value = format!("{time} {} {cause}", record.message);
            let status = match record.level {
                crate::logging::LogLevel::Warn | crate::logging::LogLevel::Error => Status::Warn,
                _ => Status::Info,
            };
            DiagnosticItem::new("Log", value.trim_end(), status)
        })
        .collect()
}

/// The parent process id of `pid`, or `None` where the system does not say.
#[cfg(target_os = "macos")]
fn parent_pid(pid: u32) -> Option<u32> {
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
    // SAFETY: `info` is a zeroed struct of `size` bytes, which the call
    // writes at most.
    let written = unsafe {
        libc::proc_pidinfo(
            pid as libc::c_int,
            libc::PROC_PIDTBSDINFO,
            0,
            (&mut info as *mut libc::proc_bsdinfo).cast(),
            size,
        )
    };
    (written == size).then_some(info.pbi_ppid)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn parent_pid(pid: u32) -> Option<u32> {
    let path = std::path::PathBuf::from(format!("/proc/{pid}/stat"));
    let fs = crate::fs::FsAccess::builder().read_only_file(&path).build().ok()?;
    let text = fs.read_text(&path).ok()?;
    // The command name is in parentheses and can hold spaces; the parent
    // process id is the second field after it.
    text.rsplit_once(')')?.1.split_whitespace().nth(1)?.parse().ok()
}

#[cfg(not(unix))]
fn parent_pid(_pid: u32) -> Option<u32> {
    None
}

#[cfg(test)]
#[path = "terminals_tests.rs"]
mod tests;
