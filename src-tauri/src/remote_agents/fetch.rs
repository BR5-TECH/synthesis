//! The one `GET` of this module. It goes through the shared TLS configuration,
//! follows a redirect to the same origin alone (RMA-FR-BRNW), and reads at most
//! a given size.

use std::time::Duration;

use crate::tls::rig_http_client;

/// The most bytes of one catalog or card document.
pub const MAX_DOCUMENT_BYTES: usize = 2 * 1024 * 1024;

/// RMA-FR-DKIS: the time limit of one read.
pub const READ_LIMIT: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FetchError {
    Unreachable,
    /// HTTP 401 or 403.
    Rejected,
    Tls,
    TimedOut,
    /// Another HTTP status that is not success.
    Status(u16),
    TooLarge,
}

/// The body of a successful `GET` of `url`, with the bearer token where one is
/// given.
pub async fn get_async(
    url: &str,
    bearer: Option<&str>,
    limit: Duration,
    max_bytes: usize,
) -> Result<Vec<u8>, FetchError> {
    let (client, record) = rig_http_client().map_err(|_| FetchError::Unreachable)?;
    let mut request = client
        .get(url)
        .header("accept", "application/json")
        .header("a2a-version", crate::protocol_exec::a2a::VERSION);
    if let Some(token) = bearer {
        request = request.bearer_auth(token);
    }
    let failed = |error: reqwest013::Error| {
        if record.take().is_some() {
            FetchError::Tls
        } else if error.is_timeout() {
            FetchError::TimedOut
        } else {
            FetchError::Unreachable
        }
    };
    let read = async {
        let mut response = request.send().await.map_err(failed)?;
        let status = response.status().as_u16();
        match status {
            200..=299 => {}
            401 | 403 => return Err(FetchError::Rejected),
            other => return Err(FetchError::Status(other)),
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(failed)? {
            body.extend_from_slice(&chunk);
            if body.len() > max_bytes {
                return Err(FetchError::TooLarge);
            }
        }
        Ok(body)
    };
    tokio::time::timeout(limit, read).await.map_err(|_| FetchError::TimedOut)?
}

/// [`get_async`] for a synchronous caller. It runs on a thread of its own, so
/// a caller on a runtime worker does not panic.
pub fn get(
    url: &str,
    bearer: Option<&str>,
    limit: Duration,
    max_bytes: usize,
) -> Result<Vec<u8>, FetchError> {
    std::thread::scope(|scope| {
        let thread = scope.spawn(|| {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|_| FetchError::Unreachable)?
                .block_on(get_async(url, bearer, limit, max_bytes))
        });
        thread.join().unwrap_or(Err(FetchError::Unreachable))
    })
}
