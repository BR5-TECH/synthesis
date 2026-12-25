//! Programs of this computer that run to their end, and where the login shell of
//! the author finds them. A terminal, Tailscale, and a proxy command use it.

use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;

/// A program of the command line opens a window of its own on Windows without
/// this (`CREATE_NO_WINDOW`).
#[cfg(windows)]
pub const NO_WINDOW: u32 = 0x0800_0000;

/// Why a program gave no output. It names the cause and never holds output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunError {
    Spawn,
    Timeout,
    /// The program ended with a failure status.
    Status,
}

/// Runs `command` with no input, and returns its standard output where it ends
/// with success inside `timeout`.
///
/// TRS-FR-OMYR: the command leads a process group of its own. A login shell can
/// start processes that keep its output pipe open after it exits, so the group
/// is stopped when the command ends or runs past its time, and the reader of
/// the output is joined with a limit. A reader that does not end is a timeout.
pub fn run_bounded(
    mut command: std::process::Command,
    timeout: Duration,
) -> Result<String, RunError> {
    use crate::child_group;
    use std::io::Read;
    use std::process::Stdio;
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    child_group::lead_group(&mut command);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, NO_WINDOW);
    let mut child = command.spawn().map_err(|_| RunError::Spawn)?;
    let mut stdout = child.stdout.take().ok_or(RunError::Spawn)?;
    // The output goes to a thread of its own, so a large capture never fills
    // the pipe while this thread waits for the exit.
    let reader = std::thread::spawn(move || {
        let mut out = Vec::new();
        let _ = stdout.read_to_end(&mut out);
        out
    });
    let started = std::time::Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < timeout => {
                std::thread::sleep(Duration::from_millis(5));
            }
            _ => {
                child_group::stop(&mut child);
                return Err(RunError::Timeout);
            }
        }
    };
    child_group::kill_group(&child);
    let out = child_group::join_bounded(reader, child_group::READER_JOIN_LIMIT, "host program")
        .ok_or(RunError::Timeout)?;
    if !status.success() {
        return Err(RunError::Status);
    }
    Ok(String::from_utf8_lossy(&out).into_owned())
}

/// TRS-FR-QPBL: the login shell, from `SHELL` where it names an executable,
/// else the platform's default shell where it exists, else `/bin/sh`.
pub fn login_shell(shell_var: Option<&str>, is_executable: impl Fn(&str) -> bool) -> String {
    if let Some(shell) = shell_var.map(str::trim).filter(|s| !s.is_empty()) {
        if is_executable(shell) {
            return shell.to_string();
        }
    }
    let platform_default = if cfg!(target_os = "macos") { "/bin/zsh" } else { "/bin/bash" };
    if is_executable(platform_default) {
        return platform_default.to_string();
    }
    "/bin/sh".to_string()
}

/// The text between the markers of [`login_path_script`].
const PATH_MARKER: &str = "__SYNTHESIS_PATH__";

/// The script a login shell runs to print its `PATH` between markers, so that
/// any text that the login files print is ignored.
pub fn login_path_script() -> String {
    format!("printf '\\n{PATH_MARKER}%s{PATH_MARKER}\\n' \"$PATH\"")
}

/// The `PATH` from the output of [`login_path_script`].
pub fn parse_login_path(output: &str) -> Option<String> {
    let start = output.find(PATH_MARKER)? + PATH_MARKER.len();
    let rest = &output[start..];
    let end = rest.find(PATH_MARKER)?;
    Some(rest[..end].to_string()).filter(|p| !p.is_empty())
}

/// The time a login shell gets to print its `PATH`.
const LOGIN_SHELL_TIMEOUT: Duration = Duration::from_secs(5);

/// The login shell's `PATH`, read once for each application process.
pub fn login_path() -> Option<&'static str> {
    static CACHE: OnceLock<Option<String>> = OnceLock::new();
    CACHE
        .get_or_init(|| {
            let shell_var = std::env::var("SHELL").ok();
            let shell = login_shell(shell_var.as_deref(), |p| {
                crate::fs::probe_entry_is_dir(Path::new(p)) == Some(false)
            });
            let mut command = std::process::Command::new(shell);
            command.args(["-l", "-c", &login_path_script()]);
            run_bounded(command, LOGIN_SHELL_TIMEOUT).ok().and_then(|out| parse_login_path(&out))
        })
        .as_deref()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMIT: Duration = Duration::from_secs(5);

    // TRS-FR-OMYR: the login shell's PATH comes from between the markers, so
    // text that the login files print is ignored.
    #[test]
    fn reads_the_login_path() {
        let out = format!("welcome!\n\n{PATH_MARKER}/opt/x/bin:/usr/bin{PATH_MARKER}\n");
        assert_eq!(parse_login_path(&out).as_deref(), Some("/opt/x/bin:/usr/bin"));
        assert_eq!(parse_login_path("no markers"), None);
        assert_eq!(parse_login_path(&format!("{PATH_MARKER}{PATH_MARKER}")), None);
    }

    // TRS-FR-OMYR: a real login shell prints its PATH between the markers.
    #[test]
    fn a_real_login_shell_prints_its_path() {
        let mut command = std::process::Command::new("/bin/sh");
        command.args(["-c", &login_path_script()]);
        let out = run_bounded(command, LOGIN_SHELL_TIMEOUT).unwrap();
        assert!(parse_login_path(&out).is_some(), "{out}");
    }

    // TRS-FR-TCBS: an output larger than a pipe buffer, as a long capture, is
    // read whole.
    #[test]
    fn a_large_output_is_read_whole() {
        let mut command = std::process::Command::new("/bin/sh");
        command.args(["-c", "yes 0123456789 | head -c 300000"]);
        assert_eq!(run_bounded(command, LIMIT).unwrap().len(), 300_000);
    }

    // TRS-FR-OMYR: a call that does not end in time is stopped and reported.
    #[test]
    fn a_call_past_its_time_is_stopped() {
        let mut command = std::process::Command::new("/bin/sh");
        command.args(["-c", "sleep 5"]);
        assert_eq!(run_bounded(command, Duration::from_millis(50)), Err(RunError::Timeout));
    }

    // TRS-FR-OMYR: a command that exits while a process it started still
    // holds its output, as a login shell can, answers at once with the output
    // the command wrote. The process it started is stopped.
    #[cfg(unix)]
    #[test]
    fn a_lingering_process_of_the_command_does_not_hold_the_call() {
        use crate::child_group::tests::lingering::{gone, pid_in, script, KillOnDrop};
        let dir = tempfile::tempdir().unwrap();
        let pid_file = dir.path().join("lingering");
        let _guard = KillOnDrop(pid_file.clone());
        let mut command = std::process::Command::new("/bin/sh");
        command.args(["-c", &script(&pid_file, "printf done")]);
        assert_eq!(run_bounded(command, Duration::from_secs(20)).unwrap(), "done");
        assert!(gone(pid_in(&pid_file)), "the process the command started is stopped");
    }

    // TRS-FR-OMYR: a failure status and a missing program are typed errors.
    #[test]
    fn failures_are_typed() {
        let mut fails = std::process::Command::new("/bin/sh");
        fails.args(["-c", "exit 1"]);
        assert_eq!(run_bounded(fails, LIMIT), Err(RunError::Status));
        let missing = std::process::Command::new("/no/such/program");
        assert_eq!(run_bounded(missing, LIMIT), Err(RunError::Spawn));
        let mut ok = std::process::Command::new("/bin/sh");
        ok.args(["-c", "printf out"]);
        assert_eq!(run_bounded(ok, LIMIT).unwrap(), "out");
    }
}
