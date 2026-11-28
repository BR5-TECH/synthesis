//! EAC-FR-GRVN: one pull of a configured image, with its own bound and the
//! launch's cancellation token.
//!
//! A pull is not a control query. It can move gigabytes, so the 30 s bound of
//! a control query would report a slow registry as a missing runtime. It has
//! its own bound, and a pull that does not end in it is an unavailable image.

use std::process::Stdio;
use std::time::Duration;

use super::{kill_tree, CancellationToken, PullEnd, RuntimeError, CANCEL_POLL};
use crate::embeddings::InheritedEnvironment;

/// How many bytes of the end of the pull's stderr are kept for the cause.
const PULL_STDERR_TAIL: usize = 4 * 1024;

/// How long the stderr reader may take to end after the client has ended. A
/// process that holds the pipe open does not keep the pull waiting.
const PULL_STDERR_GRACE: Duration = Duration::from_secs(2);

/// The cause of a failed pull: the runtime's own words on one line, cut to
/// [`protocol::VENDOR_FAILURE_LIMIT`] characters. `None` where nothing is left.
/// There is nothing to mask: a pull is given no credential.
pub(crate) fn pull_cause(text: &str) -> Option<String> {
    crate::tools::agent_exec::protocol::vendor_failure_line(text, &[])
}

/// Read a pipe to its end and keep the last [`PULL_STDERR_TAIL`] bytes, so a
/// client that writes much does not block on a full pipe.
async fn read_tail<R: tokio::io::AsyncRead + Unpin>(pipe: Option<R>) -> Vec<u8> {
    use tokio::io::AsyncReadExt;
    let Some(mut pipe) = pipe else { return Vec::new() };
    let mut tail = Vec::new();
    let mut chunk = [0u8; 4096];
    while let Ok(read) = pipe.read(&mut chunk).await {
        if read == 0 {
            break;
        }
        tail.extend_from_slice(&chunk[..read]);
        if tail.len() > PULL_STDERR_TAIL {
            tail.drain(..tail.len() - PULL_STDERR_TAIL);
        }
    }
    tail
}

/// One `docker pull` through the CLI at `program`.
///
/// The client is a process-group leader, so a stop reaches what it started.
/// Its stdout goes nowhere. Its stderr is read to its end on a task of its
/// own, so an unread pipe cannot stop the client, and the tail of it is the
/// cause of a failed pull.
pub(super) async fn cli_pull(
    program: &str,
    image: &str,
    bound: Duration,
    cancel: &CancellationToken,
) -> Result<PullEnd, RuntimeError> {
    if cancel.is_cancelled() {
        return Ok(PullEnd::Cancelled);
    }
    let mut command = tokio::process::Command::new(program);
    command
        .with_inherited_hub_environment()
        .args(["pull", "--quiet", image])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(unix)]
    command.process_group(0);
    // A client that cannot be started is a machine without a runtime.
    let mut child = command.spawn().map_err(|_| RuntimeError::Unavailable)?;
    let reader = tokio::spawn(read_tail(child.stderr.take()));

    let deadline = tokio::time::sleep(bound);
    tokio::pin!(deadline);
    let end = loop {
        tokio::select! {
            status = child.wait() => {
                break match status {
                    Ok(status) if status.success() => PullEnd::Pulled,
                    _ => PullEnd::Failed(None),
                };
            }
            _ = &mut deadline => {
                kill_tree(&mut child).await;
                break PullEnd::TimedOut;
            }
            _ = tokio::time::sleep(CANCEL_POLL) => {
                if cancel.is_cancelled() {
                    kill_tree(&mut child).await;
                    break PullEnd::Cancelled;
                }
            }
        }
    };
    if end != PullEnd::Failed(None) {
        reader.abort();
        return Ok(end);
    }
    // The client ended, so its pipe closes. A process that it started and
    // that holds the pipe gets a grace, and then the cause is not known.
    let abort = reader.abort_handle();
    let tail = match tokio::time::timeout(PULL_STDERR_GRACE, reader).await {
        Ok(Ok(tail)) => tail,
        _ => {
            abort.abort();
            Vec::new()
        }
    };
    Ok(PullEnd::Failed(pull_cause(&String::from_utf8_lossy(&tail))))
}

/// The kind of a Bollard error, which is the name of its variant, and the
/// daemon's own words where the error carries them. The Debug form of a
/// variant starts with its name.
pub(crate) fn bollard_cause(error: &bollard::errors::Error) -> String {
    use bollard::errors::Error;
    match error {
        Error::DockerStreamError { error } => format!("DockerStreamError: {error}"),
        Error::DockerResponseServerError { status_code, message } => {
            format!("DockerResponseServerError {status_code}: {message}")
        }
        other => {
            let debug = format!("{other:?}");
            debug
                .split(|c: char| !c.is_alphanumeric() && c != '_')
                .next()
                .unwrap_or("unknown")
                .to_string()
        }
    }
}

/// One pull through the Docker Engine API.
///
/// No credentials: this application authenticates to no registry, so a pull
/// that needs one fails as an unavailable image rather than by presenting
/// something.
#[cfg(not(test))]
pub(super) async fn engine_pull(
    docker: &bollard::Docker,
    image: &str,
    bound: Duration,
    cancel: &CancellationToken,
) -> Result<PullEnd, RuntimeError> {
    use futures_util::StreamExt;

    let options =
        bollard::query_parameters::CreateImageOptionsBuilder::default().from_image(image).build();
    let mut stream = docker.create_image(Some(options), None, None);
    let deadline = tokio::time::Instant::now() + bound;
    loop {
        if cancel.is_cancelled() {
            // Dropping the stream closes the request, and the daemon stops the
            // pull of a client that went away.
            return Ok(PullEnd::Cancelled);
        }
        let slice = deadline.min(tokio::time::Instant::now() + CANCEL_POLL);
        match tokio::time::timeout_at(slice, stream.next()).await {
            Err(_) if tokio::time::Instant::now() >= deadline => return Ok(PullEnd::TimedOut),
            // The slice ended without progress; look at the token again.
            Err(_) => continue,
            Ok(Some(Err(error))) => return Ok(PullEnd::Failed(pull_cause(&bollard_cause(&error)))),
            Ok(Some(Ok(_))) => continue,
            Ok(None) => break,
        }
    }
    // The pull reported no error; confirm the image is actually there rather
    // than trusting a stream that ended quietly.
    Ok(match docker.inspect_image(image).await {
        Ok(_) => PullEnd::Pulled,
        Err(error) => PullEnd::Failed(pull_cause(&bollard_cause(&error))),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // EAC-FR-GRVN: the cause of a failed Engine pull is the kind of the error
    // and the daemon's words, on one line.
    #[test]
    fn a_bollard_cause_names_the_kind_and_the_words_of_the_daemon() {
        use bollard::errors::Error;
        let stream = Error::DockerStreamError { error: "manifest unknown\n".to_string() };
        assert_eq!(
            pull_cause(&bollard_cause(&stream)).as_deref(),
            Some("DockerStreamError: manifest unknown")
        );
        let server =
            Error::DockerResponseServerError { status_code: 404, message: "not found".into() };
        assert_eq!(bollard_cause(&server), "DockerResponseServerError 404: not found");
        assert_eq!(bollard_cause(&Error::RequestTimeoutError), "RequestTimeoutError");
    }

    // EAC-FR-GRVN: the cause is one line, cut to the bound, and an empty
    // stderr gives none.
    #[test]
    fn a_pull_cause_is_one_bounded_line() {
        assert_eq!(pull_cause("  \n "), None);
        let long = format!("Error: {}", "x".repeat(1000));
        let cause = pull_cause(&long).expect("a cause");
        assert_eq!(cause.chars().count(), crate::tools::agent_exec::protocol::VENDOR_FAILURE_LIMIT);
    }

    // EAC-FR-GRVN: a client that writes more than the tail keeps is read to
    // its end, and the end is what is kept.
    #[tokio::test]
    async fn the_tail_reader_keeps_the_end_of_a_long_stream() {
        let mut text = vec![b'a'; 3 * PULL_STDERR_TAIL];
        text.extend_from_slice(b"END");
        let tail = read_tail(Some(&text[..])).await;
        assert_eq!(tail.len(), PULL_STDERR_TAIL);
        assert!(tail.ends_with(b"END"));
    }
}
