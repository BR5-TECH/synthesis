//! One step of a turn on the machine: bounded, cancelled, and ended on the
//! machine too (REX-FR-BNDS, REX-FR-SAKF, REX-FR-SXUK).

use std::time::Duration;

use super::super::runtime::CancellationToken;
use crate::compute::shell::{capture, quote, Input, OutputSink, RemoteShell};
use crate::compute::{ComputeError, ERR_CANCELLED, ERR_TIMEOUT};

/// REX-FR-BNDS: the time limits of the steps of a turn on the machine.
pub(super) const SHORT_STEP: Duration = Duration::from_secs(120);
pub(super) const LONG_STEP: Duration = Duration::from_secs(15 * 60);
/// How often a long step says how long it runs.
const PROGRESS_PERIOD: Duration = Duration::from_secs(15);
/// The part of the output of a failed step that the author reads.
const TAIL_BYTES: usize = 2000;

fn cancelled() -> ComputeError {
    ComputeError::new(ERR_CANCELLED, "The turn was cancelled.")
}

fn timed_out() -> ComputeError {
    ComputeError::new(
        ERR_TIMEOUT,
        "A step on the machine did not finish in time. Use Continue to try again.",
    )
}

/// Run one step on the machine, but stop waiting on a cancel or after `limit`. A
/// link that answers can still hold a command that hangs.
pub(super) async fn step<T>(
    cancel: &CancellationToken,
    limit: Duration,
    work: impl std::future::Future<Output = Result<T, ComputeError>>,
) -> Result<T, ComputeError> {
    tokio::pin!(work);
    let deadline = tokio::time::sleep(limit);
    tokio::pin!(deadline);
    loop {
        tokio::select! {
            answer = &mut work => return answer,
            () = &mut deadline => return Err(timed_out()),
            () = tokio::time::sleep(Duration::from_millis(100)) => {
                if cancel.is_cancelled() {
                    return Err(cancelled());
                }
            }
        }
    }
}

/// A command on the machine that can run for a long time. A closed SSH channel
/// does not end such a command, so it runs under `timeout` there, with its
/// process id in a file.
pub(super) struct MachineCommand<'a> {
    pub shell: &'a dyn RemoteShell,
    /// The folder on the machine for the process id.
    pub folder: &'a str,
    pub cancel: &'a CancellationToken,
    pub limit: Duration,
}

impl MachineCommand<'_> {
    /// Run `script` and give its exit status. A cancel and the time limit end
    /// the script and each of its processes on the machine.
    pub(super) async fn run(
        &self,
        script: &str,
        input: Input,
        sink: &mut dyn OutputSink,
    ) -> Result<u32, ComputeError> {
        let mark = format!("{}/step-{}", self.folder, crate::notes::new_note_id());
        let folder = quote(self.folder);
        let (pid, stop) = (quote(&format!("{mark}.pid")), quote(&format!("{mark}.stop")));
        // `timeout` leads a process group and passes each signal to it. The stop
        // mark covers an end that comes before the process id is written.
        let wrapped = format!(
            "mkdir -p {folder} && echo $$ >{pid} && {{ [ ! -e {stop} ] || exit 143; }} && exec timeout -k 10 {} sh -c {}",
            self.limit.as_secs().max(1),
            quote(script),
        );
        let work = async { self.shell.run(&wrapped, input, sink).await };
        let ran = step(self.cancel, self.limit, work).await;
        if ran.is_err() {
            let end = format!(
                "mkdir -p {folder} && : >{stop}; p=$(cat {pid} 2>/dev/null); [ -z \"$p\" ] || kill -TERM \"$p\" 2>/dev/null; true"
            );
            let ended = capture(self.shell, &end, Input::None);
            let _ = tokio::time::timeout(SHORT_STEP, ended).await;
        }
        // 124 is the answer of `timeout` where the limit ended the command.
        match ran? {
            124 => Err(timed_out()),
            status => Ok(status),
        }
    }
}

/// The last part of the output of a command, both streams together.
#[derive(Default)]
pub(crate) struct Tail {
    bytes: Vec<u8>,
}

impl Tail {
    fn push(&mut self, chunk: &[u8]) {
        self.bytes.extend_from_slice(chunk);
        // Twice the answer, so that a masked value is not cut in two.
        let spare = self.bytes.len().saturating_sub(2 * TAIL_BYTES);
        self.bytes.drain(..spare);
    }

    /// REX-FR-SXUK: the sentence that gives the cause of a failed step.
    pub(crate) fn cause(&self, secrets: &[&str]) -> String {
        match self.masked(secrets) {
            text if text.is_empty() => " It gave no output.".to_string(),
            text => format!(" The last lines of its output:\n{text}"),
        }
    }

    /// REX-FR-SXUK: the last lines, with no control character and no secret.
    pub(super) fn masked(&self, secrets: &[&str]) -> String {
        let text: String = String::from_utf8_lossy(&self.bytes)
            .chars()
            .map(|c| if c == '\r' { '\n' } else { c })
            .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
            .collect();
        let text = crate::tools::agent_exec::protocol::mask_secrets(&text, secrets);
        let text = redact_url_credentials(&text);
        let text = text.trim_end();
        let mut start = text.len().saturating_sub(TAIL_BYTES);
        while !text.is_char_boundary(start) {
            start += 1;
        }
        // A line that the limit cut is left out.
        match text[start..].split_once('\n') {
            Some((_, whole)) if start > 0 => whole.to_string(),
            _ => text[start..].to_string(),
        }
    }
}

/// `scheme://user:pass@host` gives `scheme://***@host`.
fn redact_url_credentials(text: &str) -> String {
    static USERINFO: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let pattern =
        USERINFO.get_or_init(|| regex::Regex::new(r"://[^/\s@]+@").expect("a valid pattern"));
    pattern.replace_all(text, "://***@").into_owned()
}

impl OutputSink for Tail {
    fn stdout(&mut self, chunk: &[u8]) {
        self.push(chunk);
    }

    fn stderr(&mut self, chunk: &[u8]) {
        self.push(chunk);
    }
}

/// REX-FR-SXUK: run `work`, and report how long it runs.
pub(crate) async fn with_elapsed<T>(
    work: impl std::future::Future<Output = T>,
    label: &str,
    report: &(dyn Fn(&str) + Sync),
) -> T {
    let started = tokio::time::Instant::now();
    let mut ticks = tokio::time::interval_at(started + PROGRESS_PERIOD, PROGRESS_PERIOD);
    tokio::pin!(work);
    loop {
        tokio::select! {
            done = &mut work => return done,
            _ = ticks.tick() => {
                let seconds = started.elapsed().as_secs();
                report(&format!("{label}, {} min {} s", seconds / 60, seconds % 60));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // REX-FR-SXUK: the author reads the last whole lines, with no control
    // character and no credential.
    #[test]
    fn the_tail_of_a_failed_step_is_bounded_and_masked() {
        let mut tail = Tail::default();
        tail.push("early line\n".repeat(1000).as_bytes());
        tail.push(b"\x1b[31mfetch https://bob:hunter22@reg.example/v2\r\ntoken-12345678 refused\n");

        let text = tail.masked(&["token-12345678"]);

        assert!(text.len() <= TAIL_BYTES && text.starts_with("early line\n"), "{text}");
        assert!(text.contains("https://***@reg.example/v2"), "{text}");
        assert!(!text.contains("token-12345678") && !text.contains('\x1b'), "{text}");
    }

    // REX-FR-SXUK: a long step says how long it runs.
    #[tokio::test(start_paused = true)]
    async fn a_long_step_reports_the_elapsed_time() {
        let reports = std::sync::Mutex::new(Vec::new());
        let report = |text: &str| reports.lock().unwrap().push(text.to_string());

        with_elapsed(tokio::time::sleep(Duration::from_secs(65)), "Building", &report).await;

        assert_eq!(
            *reports.lock().unwrap(),
            [
                "Building, 0 min 15 s",
                "Building, 0 min 30 s",
                "Building, 0 min 45 s",
                "Building, 1 min 0 s"
            ]
        );
    }

    #[cfg(target_os = "linux")]
    mod linux {
        use super::*;
        use crate::compute::tests::LocalMachine;

        // REX-FR-SAKF: the time limit ends the command on the machine, also
        // where the closed channel does not.
        #[tokio::test]
        async fn the_time_limit_ends_the_command_on_the_machine() {
            let directory = tempfile::tempdir().unwrap();
            let machine = LocalMachine::new(Vec::new());
            machine.detaches.store(true, std::sync::atomic::Ordering::SeqCst);
            let pid = directory.path().join("pid");
            let script = format!("echo $$ >'{}'; exec sleep 30", pid.display());
            let command = MachineCommand {
                shell: machine.as_ref(),
                folder: &directory.path().display().to_string(),
                cancel: &CancellationToken::new(),
                limit: Duration::from_secs(1),
            };

            let ended = command.run(&script, Input::None, &mut Tail::default()).await;

            assert_eq!(ended.unwrap_err().code, ERR_TIMEOUT);
            let stat = std::fs::read_to_string(&pid).unwrap();
            let stat = format!("/proc/{}/stat", stat.trim());
            let ends = tokio::time::Instant::now() + Duration::from_secs(20);
            while std::fs::read_to_string(&stat).is_ok_and(|stat| !stat.contains(") Z ")) {
                assert!(tokio::time::Instant::now() < ends, "the process still runs");
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        }
    }
}
