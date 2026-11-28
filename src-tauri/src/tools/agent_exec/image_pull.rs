//! EAC-FR-38 / EAC-FR-GRVN: make the configured image present before a
//! launch, and log the pull where one is necessary.
//!
//! One helper for every caller of the seam, so the launch and the image probe
//! give the same answer and the same records for the same pull.

use std::time::Instant;

use super::runtime::{PullEnd, PULL_TIMEOUT};
use super::*;

/// What the image check of one launch found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ImageReady {
    /// The image is in the local image store, already or after a pull.
    Present,
    /// The caller cancelled during the pull (EAC-FR-25).
    Cancelled,
}

/// Inspect first, so an image the author built locally runs without a
/// registry ever being reached. Then one pull, bounded by [`PULL_TIMEOUT`] and
/// stopped by `cancel`. A pull that fails or does not end in time is
/// `ImageUnavailable`, never `Unavailable` (EAC-FR-GRVN).
pub(super) async fn ensure_image<S: LogSink + Clone + Send + Sync + 'static>(
    sink: &S,
    runtime: &dyn DockerRuntime,
    image: &str,
    cancel: &CancellationToken,
) -> Result<ImageReady, RuntimeError> {
    if runtime.has_image(image).await? {
        return Ok(ImageReady::Present);
    }
    let started = Instant::now();
    logging::log_info(
        sink,
        &BUFFER,
        &[Domain::Ai, Domain::Backend],
        "configured image pull started",
        log_fields! { "image" => image },
    );
    let end = match runtime.pull_image(image, cancel.clone()).await {
        Ok(end) => end,
        Err(error) => {
            logging::log_warn(
                sink,
                &BUFFER,
                &[Domain::Ai, Domain::Backend],
                "configured image pull could not start",
                log_fields! {
                    "image" => image,
                    "duration_ms" => started.elapsed().as_millis() as u64,
                },
            );
            return Err(error);
        }
    };
    let duration_ms = started.elapsed().as_millis() as u64;
    match end {
        PullEnd::Pulled => {
            logging::log_info(
                sink,
                &BUFFER,
                &[Domain::Ai, Domain::Backend],
                "configured image pull finished",
                log_fields! { "image" => image, "duration_ms" => duration_ms },
            );
            Ok(ImageReady::Present)
        }
        PullEnd::Cancelled => {
            logging::log_info(
                sink,
                &BUFFER,
                &[Domain::Ai, Domain::Backend],
                "configured image pull was cancelled",
                log_fields! { "image" => image, "duration_ms" => duration_ms },
            );
            Ok(ImageReady::Cancelled)
        }
        PullEnd::Failed => {
            logging::log_warn(
                sink,
                &BUFFER,
                &[Domain::Ai, Domain::Backend],
                "configured image pull failed",
                log_fields! { "image" => image, "duration_ms" => duration_ms },
            );
            Err(RuntimeError::ImageUnavailable)
        }
        PullEnd::TimedOut => {
            logging::log_warn(
                sink,
                &BUFFER,
                &[Domain::Ai, Domain::Backend],
                "configured image pull timed out",
                log_fields! {
                    "image" => image,
                    "duration_ms" => duration_ms,
                    "limit_ms" => PULL_TIMEOUT.as_millis() as u64,
                },
            );
            Err(RuntimeError::ImageUnavailable)
        }
    }
}
