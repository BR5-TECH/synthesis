//! Bounds for a host child process that runs to its end on a blocking thread.
//!
//! A program can start processes of its own (a login shell its rc files, the
//! Docker CLI its build plugin). Those processes keep the output pipes open
//! after the program itself is gone, so a reader of the pipe does not end and
//! a join of that reader waits for ever. So the child leads a process group of
//! its own, the whole group is stopped when the run ends or is stopped, and a
//! reader is joined with a time limit.

use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// How long a reader of a child's output may run on after the group is gone.
pub const READER_JOIN_LIMIT: Duration = Duration::from_secs(2);

/// Make the child of `command` the leader of a new process group, so that
/// [`kill_group`] reaches every process it starts. Has no effect where the
/// platform has no process groups.
pub fn lead_group(command: &mut std::process::Command) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    #[cfg(not(unix))]
    let _ = command;
}

/// Stop every process of the group that `child` leads. A group that is already
/// gone is the result asked for, so a failure is not reported.
pub fn kill_group(child: &std::process::Child) {
    #[cfg(unix)]
    {
        // SAFETY: `killpg` takes plain integers and touches no memory of this
        // process.
        unsafe {
            libc::killpg(child.id() as libc::pid_t, libc::SIGKILL);
        }
    }
    #[cfg(not(unix))]
    let _ = child;
}

/// Stop the group, then the child, and reap the child.
pub fn stop(child: &mut std::process::Child) {
    kill_group(child);
    let _ = child.kill();
    let _ = child.wait();
}

/// Join `reader`, or give up after `limit`. A reader that does not end in time
/// is left to end alone and is logged with `what`, and the answer is `None`.
/// A reader that panicked is logged and also gives `None`.
pub fn join_bounded<T: Send + 'static>(
    reader: JoinHandle<T>,
    limit: Duration,
    what: &str,
) -> Option<T> {
    let deadline = Instant::now() + limit;
    while !reader.is_finished() {
        if Instant::now() >= deadline {
            log_reader("a child process output reader did not end in time", what);
            return None;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    match reader.join() {
        Ok(value) => Some(value),
        Err(_) => {
            log_reader("a child process output reader panicked", what);
            None
        }
    }
}

fn log_reader(message: &str, what: &str) {
    crate::logging::log_warn(
        &crate::logging::Unpublished,
        &crate::logging::BUFFER,
        &[crate::logging::Domain::Backend],
        message,
        crate::log_fields! { "process" => what },
    );
}

#[cfg(test)]
pub(crate) mod tests;
