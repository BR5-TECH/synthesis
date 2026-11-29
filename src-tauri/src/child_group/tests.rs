//! The tests of `child_group.rs`, and the helpers other tests use for a
//! process that a child starts and that outlives it.

use super::*;

/// Test helpers for a process that a child starts and that outlives it.
#[cfg(unix)]
pub(crate) mod lingering {
    use std::time::{Duration, Instant};

    /// A shell script that starts a `sleep 120` holding the output of the
    /// shell, writes its pid to `pid_file` whole (a reader never sees half a
    /// pid), and then runs `then`.
    pub(crate) fn script(pid_file: &std::path::Path, then: &str) -> String {
        let file = pid_file.to_string_lossy();
        format!("sleep 120 & echo $! > '{file}.tmp' && mv '{file}.tmp' '{file}'; {then}")
    }

    /// The pid in `file`, written by [`script`].
    pub(crate) fn pid_in(file: &std::path::Path) -> libc::pid_t {
        std::fs::read_to_string(file).expect("the pid file").trim().parse().expect("a pid")
    }

    /// Wait for the state "process `pid` is gone". A killed process whose
    /// parent is gone is reaped by the system, which can take a moment.
    pub(crate) fn gone(pid: libc::pid_t) -> bool {
        let until = Instant::now() + Duration::from_secs(20);
        while Instant::now() < until {
            // SAFETY: signal 0 sends nothing; it asks whether the process exists.
            if unsafe { libc::kill(pid, 0) } == -1 {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    /// Kills the process whose pid is in the file when the test ends, also
    /// where an assert failed, so no `sleep 120` outlives the test.
    pub(crate) struct KillOnDrop(pub(crate) std::path::PathBuf);

    impl Drop for KillOnDrop {
        fn drop(&mut self) {
            let pid = std::fs::read_to_string(&self.0).ok().and_then(|t| t.trim().parse().ok());
            if let Some(pid) = pid {
                // SAFETY: `kill` touches no memory of this process.
                unsafe {
                    libc::kill(pid, libc::SIGKILL);
                }
            }
        }
    }
}

/// A shell that starts a `sleep 120` holding its standard output, writes
/// the pid of the sleep to `pid_file`, then exits at once.
#[cfg(unix)]
fn shell_with_a_lingering_child(pid_file: &std::path::Path) -> std::process::Child {
    use std::process::{Command, Stdio};
    let mut command = Command::new("/bin/sh");
    command
        .args(["-c", &lingering::script(pid_file, "echo started")])
        .stdin(Stdio::null())
        .stdout(Stdio::piped());
    lead_group(&mut command);
    command.spawn().unwrap()
}

// TRS-FR-OMYR: a process the child started is stopped with the group, so
// the reader of the pipe it held ends. The sleep holds the pipe for 120 s,
// far past the 10 s limit of the join, so only the group stop ends it.
#[cfg(unix)]
#[test]
fn killing_the_group_ends_a_reader_that_a_grandchild_held_open() {
    use lingering::{gone, pid_in, KillOnDrop};
    use std::io::Read;
    let dir = tempfile::tempdir().unwrap();
    let pid_file = dir.path().join("grandchild");
    let _guard = KillOnDrop(pid_file.clone());
    let mut child = shell_with_a_lingering_child(&pid_file);
    let mut stdout = child.stdout.take().unwrap();
    let reader = std::thread::spawn(move || {
        let mut out = String::new();
        let _ = stdout.read_to_string(&mut out);
        out
    });
    let _ = child.wait();
    let grandchild = pid_in(&pid_file);
    kill_group(&child);
    let out = join_bounded(reader, Duration::from_secs(10), "test").expect("the reader ends");
    assert_eq!(out, "started\n");
    assert!(gone(grandchild), "the grandchild is stopped with its group");
}

// TRS-FR-OMYR: a reader that does not end inside its limit is given up,
// and the join answers `None` rather than waiting.
#[test]
fn a_reader_past_its_limit_is_given_up() {
    let (_hold, rx) = std::sync::mpsc::channel::<()>();
    let reader = std::thread::spawn(move || rx.recv().is_ok());
    assert_eq!(join_bounded(reader, Duration::ZERO, "test"), None);
}

// A reader that ends answers its value.
#[test]
fn a_finished_reader_answers_its_value() {
    let reader = std::thread::spawn(|| 7);
    assert_eq!(join_bounded(reader, Duration::from_secs(30), "test"), Some(7));
}
