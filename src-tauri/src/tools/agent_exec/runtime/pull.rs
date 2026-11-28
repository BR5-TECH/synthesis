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

/// One `docker pull` through the CLI at `program`.
///
/// The client is a process-group leader, so a stop reaches what it started.
/// Its streams go nowhere: the runtime's own words are not logged, and an
/// unread pipe could stop the client.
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
        .stderr(Stdio::null())
        .kill_on_drop(true);
    #[cfg(unix)]
    command.process_group(0);
    // A client that cannot be started is a machine without a runtime.
    let mut child = command.spawn().map_err(|_| RuntimeError::Unavailable)?;

    let deadline = tokio::time::sleep(bound);
    tokio::pin!(deadline);
    loop {
        tokio::select! {
            status = child.wait() => {
                return Ok(match status {
                    Ok(status) if status.success() => PullEnd::Pulled,
                    _ => PullEnd::Failed,
                });
            }
            _ = &mut deadline => {
                kill_tree(&mut child).await;
                return Ok(PullEnd::TimedOut);
            }
            _ = tokio::time::sleep(CANCEL_POLL) => {
                if cancel.is_cancelled() {
                    kill_tree(&mut child).await;
                    return Ok(PullEnd::Cancelled);
                }
            }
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
            Ok(Some(Err(_))) => return Ok(PullEnd::Failed),
            Ok(Some(Ok(_))) => continue,
            Ok(None) => break,
        }
    }
    // The pull reported no error; confirm the image is actually there rather
    // than trusting a stream that ended quietly.
    Ok(match docker.inspect_image(image).await {
        Ok(_) => PullEnd::Pulled,
        Err(_) => PullEnd::Failed,
    })
}
