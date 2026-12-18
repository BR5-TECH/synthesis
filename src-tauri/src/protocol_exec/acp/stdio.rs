//! The `acp_stdio` transport (EAP-FR-KGSE): newline-delimited JSON-RPC on the
//! stdin and the stdout of a container command.

use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

use super::container::{StdioContainer, StdioContainerHandle};
use super::{require_object, BoxFuture, MessageTransport, TransportError};

/// The longest line read from the agent, in bytes. A longer line is not a
/// message this client reads.
pub const MAX_LINE_BYTES: usize = 16 * 1024 * 1024;

/// One stdio connection to the agent of a running container.
pub struct StdioTransport {
    stdin: Option<Box<dyn tokio::io::AsyncWrite + Send + Unpin>>,
    stdout: BufReader<Box<dyn tokio::io::AsyncRead + Send + Unpin>>,
    handle: Option<Box<dyn StdioContainerHandle>>,
    line: Vec<u8>,
}

impl StdioTransport {
    pub fn new(container: StdioContainer) -> Self {
        StdioTransport {
            stdin: Some(container.stdin),
            stdout: BufReader::new(container.stdout),
            handle: Some(container.handle),
            line: Vec::new(),
        }
    }

    /// PAB-FR-BIGE: why the container ended before it answered, where it could
    /// not start at all.
    pub async fn start_failure(&mut self) -> Option<String> {
        match self.handle.as_mut() {
            Some(handle) => handle.start_failure().await,
            None => None,
        }
    }
}

impl MessageTransport for StdioTransport {
    fn send<'a>(&'a mut self, message: &'a Value) -> BoxFuture<'a, Result<(), TransportError>> {
        Box::pin(async move {
            require_object(message)?;
            let Some(stdin) = self.stdin.as_mut() else {
                return Err(TransportError::Closed);
            };
            let mut bytes = message.to_string().into_bytes();
            bytes.push(b'\n');
            let written = match stdin.write_all(&bytes).await {
                Ok(()) => stdin.flush().await,
                Err(error) => Err(error),
            };
            if written.is_ok() {
                return Ok(());
            }
            // PAB-FR-BIGE: a container that could not start closes its stdin.
            match self.start_failure().await {
                Some(message) => Err(TransportError::ImageUnavailable(message)),
                None => Err(TransportError::Closed),
            }
        })
    }

    fn receive(&mut self) -> BoxFuture<'_, Result<Option<Value>, TransportError>> {
        Box::pin(async move {
            loop {
                self.line.clear();
                let read = (&mut self.stdout)
                    .take(MAX_LINE_BYTES as u64 + 1)
                    .read_until(b'\n', &mut self.line)
                    .await
                    .map_err(|_| TransportError::Closed)?;
                if read == 0 {
                    // PAB-FR-BIGE: a container that could not start ends its
                    // stdout at once; the runtime's message says why.
                    if let Some(message) = self.start_failure().await {
                        return Err(TransportError::ImageUnavailable(message));
                    }
                    return Ok(None);
                }
                if self.line.len() > MAX_LINE_BYTES {
                    return Err(TransportError::Protocol("line_too_long"));
                }
                let text = String::from_utf8_lossy(&self.line);
                let text = text.trim();
                if text.is_empty() {
                    continue;
                }
                let value: Value = serde_json::from_str(text)
                    .map_err(|_| TransportError::Protocol("unparsable_message"))?;
                return Ok(Some(value));
            }
        })
    }

    fn close(&mut self) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            if let Some(mut stdin) = self.stdin.take() {
                let _ = stdin.shutdown().await;
            }
            if let Some(handle) = self.handle.take() {
                handle.remove().await;
            }
        })
    }
}
