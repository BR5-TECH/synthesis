//! One connection to one MCP server (MCS-FR-BYBA, MCS-FR-APCF to MCS-FR-LZBV).
//!
//! The [`Connector`] seam opens a session; the production one speaks to a
//! local process or to a Streamable HTTP endpoint, and the tests give an
//! in-process server instead. The manager owns what a session becomes after it
//! opens.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use rmcp::model::{ClientCapabilities, ClientConfig, Implementation};
use rmcp::service::{NotificationContext, RunningService};
use rmcp::{ClientHandler, RoleClient};
use tokio::sync::mpsc;

use super::config::{HttpTransport, McpAuth, McpServer, McpTransport, StdioTransport};
use super::manager::McpObserver;
use super::secrets::{env_slot, header_slot, McpSecrets, SecretOwner, BEARER_SLOT};
use super::status::McpFailure;
use crate::log_fields;
use crate::logging::LogLevel;
use crate::openspec::cli::{search_directories, CliEnvironment, CliProbe, RealCliProbe};

/// MCS-FR-ROVQ: how many lines of standard error a session keeps.
pub const STDERR_TAIL_LINES: usize = 20;

/// MCS-FR-ROVQ: how many bytes of one line of standard error a session keeps.
pub const STDERR_LINE_BYTES: usize = 4096;

/// Something a server told this client after the handshake.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClientEvent {
    /// MCS-FR-XDZK: `notifications/tools/list_changed`.
    ToolsChanged,
}

/// The client side of one session. It answers the server with the identity of
/// the application, and passes on the notifications the manager acts on.
#[derive(Clone)]
pub struct McpClient {
    events: mpsc::UnboundedSender<ClientEvent>,
    /// MCS-FR-BLBG: the process group of a `stdio` server. It is stopped when
    /// the last copy of the client goes, which is when its session ends.
    group: Option<Arc<ProcessGroup>>,
}

impl McpClient {
    pub fn new() -> (Self, mpsc::UnboundedReceiver<ClientEvent>) {
        let (events, receiver) = mpsc::unbounded_channel();
        (Self { events, group: None }, receiver)
    }
}

/// MCS-FR-BLBG: the process group a `stdio` server leads. A server that exits
/// when its input closes leaves the processes it started; dropping this stops
/// them all.
pub struct ProcessGroup(#[allow(dead_code)] u32);

impl Drop for ProcessGroup {
    fn drop(&mut self) {
        #[cfg(unix)]
        if let Ok(group) = libc::pid_t::try_from(self.0) {
            // SAFETY: `killpg` takes plain integers. A group that already ended
            // gives `ESRCH`, which changes nothing.
            unsafe {
                libc::killpg(group, libc::SIGKILL);
            }
        }
    }
}

impl ClientHandler for McpClient {
    async fn on_tool_list_changed(&self, _context: NotificationContext<RoleClient>) {
        let _ = self.events.send(ClientEvent::ToolsChanged);
    }

    fn get_info(&self) -> ClientConfig {
        ClientConfig::new(
            ClientCapabilities::default(),
            Implementation::new("Synthesis", env!("CARGO_PKG_VERSION")),
        )
    }
}

/// An open session.
pub type McpSession = RunningService<RoleClient, McpClient>;

/// MCS-FR-ROVQ: the last lines of standard error of a `stdio` server, in memory
/// alone.
#[derive(Clone)]
pub struct StderrTail {
    lines: Arc<Mutex<VecDeque<String>>>,
    closed: Arc<tokio::sync::watch::Sender<bool>>,
}

impl Default for StderrTail {
    fn default() -> Self {
        Self { lines: Arc::default(), closed: Arc::new(tokio::sync::watch::channel(false).0) }
    }
}

impl StderrTail {
    pub fn push(&self, line: String) {
        if let Ok(mut lines) = self.lines.lock() {
            if lines.len() == STDERR_TAIL_LINES {
                lines.pop_front();
            }
            lines.push_back(line);
        }
    }

    pub fn lines(&self) -> Vec<String> {
        self.lines.lock().map(|lines| lines.iter().cloned().collect()).unwrap_or_default()
    }

    /// The pipe reached its end.
    pub fn close(&self) {
        self.closed.send_replace(true);
    }

    /// Whether the pipe reached its end.
    pub fn is_closed(&self) -> bool {
        *self.closed.borrow()
    }

    /// Wait until the pipe reaches its end, or until `limit` passes.
    pub async fn wait_closed(&self, limit: std::time::Duration) {
        let mut closed = self.closed.subscribe();
        let _ = tokio::time::timeout(limit, closed.wait_for(|closed| *closed)).await;
    }
}

/// What one connection attempt is given.
pub struct ConnectRequest {
    /// Where the secrets of the server are (MCS-FR-SBND, MCS-FR-VHBK).
    pub owner: SecretOwner,
    /// The active worktree (MCS-FR-KLQS).
    pub root: PathBuf,
    pub server: McpServer,
    pub secrets: Arc<dyn McpSecrets>,
    pub client: McpClient,
    pub stderr: StderrTail,
    /// MCS-FR-ROVQ: where a read error of standard error is recorded.
    pub observer: Arc<dyn McpObserver>,
}

/// Why an attempt did not give a session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectError {
    Failure(McpFailure),
    /// MCS-FR-PXRJ: a declared slot lost its value since the gate.
    NeedsSecret,
    /// MCS-FR-MGCJ, MCS-FR-SQWD: the server wants a new sign-in.
    NeedsSignIn,
}

/// The seam through which the manager opens a session.
#[async_trait::async_trait]
pub trait Connector: Send + Sync {
    async fn connect(&self, request: ConnectRequest) -> Result<McpSession, ConnectError>;
}

/// The production connector.
pub struct RealConnector;

#[async_trait::async_trait]
impl Connector for RealConnector {
    async fn connect(&self, request: ConnectRequest) -> Result<McpSession, ConnectError> {
        match &request.server.transport {
            McpTransport::Stdio(stdio) => connect_stdio(&request, stdio).await,
            McpTransport::Http(http) => connect_http(&request, http).await,
        }
    }
}

fn secret(request: &ConnectRequest, slot: &str) -> Result<String, ConnectError> {
    match request.secrets.get(&request.owner, &request.server.id, slot) {
        Ok(Some(value)) => Ok(value),
        Ok(None) => Err(ConnectError::NeedsSecret),
        Err(_) => Err(ConnectError::Failure(McpFailure::KeychainUnavailable)),
    }
}

// ---------------------------------------------------------------------------
// stdio
// ---------------------------------------------------------------------------

/// MCS-FR-KLQS: the working directory of a `stdio` server.
pub fn working_directory(root: &Path, stdio: &StdioTransport) -> PathBuf {
    match &stdio.cwd {
        Some(cwd) => root.join(cwd),
        None => root.to_path_buf(),
    }
}

/// MCS-FR-APCF: the executable of a `command`. A bare name is searched in the
/// directories of the OpenSpec CLI; a path resolves against the working
/// directory.
pub fn resolve_command(
    command: &str,
    workdir: &Path,
    env: &CliEnvironment,
    probe: &dyn CliProbe,
) -> Option<PathBuf> {
    let has_separator = command.contains('/') || (cfg!(windows) && command.contains('\\'));
    if has_separator {
        let path = workdir.join(command);
        return probe.is_executable(&path).then_some(path);
    }
    let names: Vec<String> = if cfg!(windows) {
        vec![format!("{command}.exe"), format!("{command}.cmd"), command.to_string()]
    } else {
        vec![command.to_string()]
    };
    search_directories(env, probe).into_iter().find_map(|dir| {
        names.iter().map(|name| dir.join(name)).find(|path| probe.is_executable(path))
    })
}

/// MCS-FR-KAYL: `PATH` for the child — the folder of the executable, then the
/// search directories, then nothing else; the search directories already start
/// with the inherited `PATH`.
pub fn child_path(
    executable: &Path,
    env: &CliEnvironment,
    probe: &dyn CliProbe,
) -> std::ffi::OsString {
    let mut dirs: Vec<PathBuf> = executable.parent().map(Path::to_path_buf).into_iter().collect();
    for dir in search_directories(env, probe) {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    std::env::join_paths(dirs).unwrap_or_default()
}

async fn connect_stdio(
    request: &ConnectRequest,
    stdio: &StdioTransport,
) -> Result<McpSession, ConnectError> {
    let transport = match start_stdio(request, stdio) {
        Ok(transport) => transport,
        Err(error) => {
            // No reader of standard error started, so no line comes: the tail
            // is at its end now, and a failed test does not wait for it.
            request.stderr.close();
            return Err(error);
        }
    };
    let mut client = request.client.clone();
    client.group = transport.id().map(|pid| Arc::new(ProcessGroup(pid)));
    rmcp::serve_client(client, transport)
        .await
        .map_err(|error| classify(&error, true, McpAuth::None, None))
}

/// Start the process of a `stdio` server, and the reader of its standard
/// error. Called on a Tokio runtime, which runs the reader.
fn start_stdio(
    request: &ConnectRequest,
    stdio: &StdioTransport,
) -> Result<rmcp::transport::TokioChildProcess, ConnectError> {
    let workdir = working_directory(&request.root, stdio);
    let env = CliEnvironment::from_process();
    let probe = RealCliProbe;
    let executable = resolve_command(&stdio.command, &workdir, &env, &probe)
        .ok_or(ConnectError::Failure(McpFailure::CommandNotFound))?;
    let mut command = tokio::process::Command::new(&executable);
    command.args(&stdio.args).current_dir(&workdir);
    command.env("PATH", child_path(&executable, &env, &probe));
    for (name, value) in &stdio.env {
        command.env(name, value);
    }
    // MCS-FR-TNYA: the values are kept to mask them in standard error.
    let mut secret_values = Vec::with_capacity(stdio.secret_env.len());
    for name in &stdio.secret_env {
        let value = secret(request, &env_slot(name))?;
        command.env(name, &value);
        secret_values.push(value);
    }
    let mut wrapped = process_wrap::tokio::CommandWrap::from(command);
    // MCS-FR-BLBG: the server leads its own group, so a stop reaches every
    // process it started.
    #[cfg(unix)]
    wrapped.wrap(process_wrap::tokio::ProcessGroup::leader());
    #[cfg(windows)]
    wrapped.wrap(process_wrap::tokio::JobObject);
    let (transport, stderr) = rmcp::transport::TokioChildProcess::builder(wrapped)
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|error| {
            ConnectError::Failure(if error.kind() == std::io::ErrorKind::NotFound {
                McpFailure::CommandNotFound
            } else {
                McpFailure::ProcessExited
            })
        })?;
    if let Some(stderr) = stderr {
        let tail = request.stderr.clone();
        let observer = Arc::clone(&request.observer);
        let server = request.server.id.clone();
        tokio::spawn(async move {
            drain_stderr(stderr, &tail, &secret_values, observer.as_ref(), &server).await;
        });
    } else {
        request.stderr.close();
    }
    Ok(transport)
}

/// MCS-FR-ROVQ, MCS-FR-TNYA: read standard error of `server` to its end into
/// `tail`, record a read error at `WARN`, and close the tail.
pub async fn drain_stderr<R>(
    stream: R,
    tail: &StderrTail,
    secrets: &[String],
    observer: &dyn McpObserver,
    server: &str,
) where
    R: tokio::io::AsyncRead + Unpin,
{
    if let Err(error) = read_stderr(stream, tail, secrets).await {
        // MCS-FR-ROVQ: the kind of the error, and no line of the stream.
        observer.log(
            LogLevel::Warn,
            "mcp server standard error could not be read",
            log_fields! { "server" => server, "errorKind" => format!("{:?}", error.kind()) },
        );
    }
    tail.close();
}

/// MCS-FR-ROVQ, MCS-FR-TNYA: read standard error to its end into `tail`.
///
/// A line is decoded with the replacement of each byte that is not UTF-8, has
/// each of `secrets` masked, and keeps its first [`STDERR_LINE_BYTES`] bytes. The
/// rest of an over-long line is read and dropped, so a line with no line break
/// takes no more memory than that. Only the end of the stream or a read error
/// stops the read: a pipe that is read to its end never fills, so the server
/// never blocks or fails on a write to it.
pub async fn read_stderr<R>(stream: R, tail: &StderrTail, secrets: &[String]) -> std::io::Result<()>
where
    R: tokio::io::AsyncRead + Unpin,
{
    use tokio::io::AsyncBufReadExt;
    let longest = secrets.iter().map(String::len).max().unwrap_or(0);
    // The kept bytes hold a whole secret that starts inside the first
    // `STDERR_LINE_BYTES`, so the cut can move to its end (`stderr_cut`).
    let keep = STDERR_LINE_BYTES + longest;
    let mut reader = tokio::io::BufReader::new(stream);
    let mut line: Vec<u8> = Vec::new();
    loop {
        let chunk = reader.fill_buf().await?;
        if chunk.is_empty() {
            if !line.is_empty() {
                push_stderr_line(tail, &line, secrets);
            }
            return Ok(());
        }
        let (part, consumed, ended) = match chunk.iter().position(|byte| *byte == b'\n') {
            Some(at) => (&chunk[..at], at + 1, true),
            None => (chunk, chunk.len(), false),
        };
        let room = keep.saturating_sub(line.len());
        line.extend_from_slice(&part[..part.len().min(room)]);
        reader.consume(consumed);
        if ended {
            push_stderr_line(tail, &line, secrets);
            line.clear();
        }
    }
}

/// MCS-FR-ROVQ, MCS-FR-TNYA: one line of standard error, as the tail keeps it.
///
/// The cut is made on the raw bytes, before the mask. A masked form is shorter
/// than its secret, so a cut made after the mask could keep the head of a later
/// secret that the mask did not see whole.
fn push_stderr_line(tail: &StderrTail, bytes: &[u8], secrets: &[String]) {
    let cut = stderr_cut(bytes, secrets);
    let kept = &bytes[..cut];
    let kept = if cut == bytes.len() { kept.strip_suffix(b"\r").unwrap_or(kept) } else { kept };
    let text = String::from_utf8_lossy(kept);
    let refs: Vec<&str> = secrets.iter().map(String::as_str).collect();
    tail.push(crate::implementation_agents::protocol::mask_secrets(&text, &refs));
}

/// MCS-FR-ROVQ, MCS-FR-TNYA: where a line of standard error is cut.
///
/// At most [`STDERR_LINE_BYTES`], moved forward to the end of a secret that
/// stands across that point, so the mask sees each kept secret whole and no
/// part of a secret after the cut is kept. Then moved back to the start of a
/// character, so the cut splits no character.
fn stderr_cut(bytes: &[u8], secrets: &[String]) -> usize {
    let mut cut = bytes.len().min(STDERR_LINE_BYTES);
    loop {
        let mut moved = false;
        for secret in secrets.iter().map(String::as_bytes).filter(|s| !s.is_empty()) {
            let first = cut.saturating_sub(secret.len() - 1);
            let across = (first..cut).find(|&start| {
                let end = start + secret.len();
                end > cut && bytes.get(start..end) == Some(secret)
            });
            if let Some(start) = across {
                cut = start + secret.len();
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    // The reader can stop a long line inside a character, so the end is
    // checked too. A secret is text, so the end of one is a whole character.
    without_partial_character(bytes, cut)
}

/// `cut`, moved back to the start of a character that does not end before it.
fn without_partial_character(bytes: &[u8], cut: usize) -> usize {
    for at in (cut.saturating_sub(3)..cut).rev() {
        let byte = bytes[at];
        if byte & 0b1100_0000 == 0b1000_0000 {
            continue;
        }
        let width = match byte {
            0xF0.. => 4,
            0xE0.. => 3,
            0xC0.. => 2,
            _ => 1,
        };
        return if at + width > cut { at } else { cut };
    }
    cut
}

// ---------------------------------------------------------------------------
// Streamable HTTP
// ---------------------------------------------------------------------------

/// MCS-FR-MDBI: the plain and the secret headers of a request.
fn headers_of(
    request: &ConnectRequest,
    http: &HttpTransport,
) -> Result<HashMap<http::HeaderName, http::HeaderValue>, ConnectError> {
    let mut headers = HashMap::new();
    let protocol = ConnectError::Failure(McpFailure::ProtocolError);
    for (name, value) in &http.headers {
        let name = http::HeaderName::from_bytes(name.as_bytes()).map_err(|_| protocol)?;
        let value = http::HeaderValue::from_str(value).map_err(|_| protocol)?;
        headers.insert(name, value);
    }
    for name in &http.secret_headers {
        let value = secret(request, &header_slot(name))?;
        let name = http::HeaderName::from_bytes(name.as_bytes()).map_err(|_| protocol)?;
        let mut value = http::HeaderValue::from_str(&value).map_err(|_| protocol)?;
        value.set_sensitive(true);
        headers.insert(name, value);
    }
    Ok(headers)
}

/// Whether a URL names this machine. Discovery refuses private addresses unless
/// it is told otherwise, and a local server is a valid record (MCS-FR-XDGN).
pub fn is_loopback(url: &str) -> bool {
    url::Url::parse(url).is_ok_and(|url| {
        matches!(
            url.host(),
            Some(url::Host::Domain("localhost"))
                | Some(url::Host::Ipv4(std::net::Ipv4Addr::LOCALHOST))
                | Some(url::Host::Ipv6(std::net::Ipv6Addr::LOCALHOST))
        )
    })
}

async fn connect_http(
    request: &ConnectRequest,
    http: &HttpTransport,
) -> Result<McpSession, ConnectError> {
    use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
    use rmcp::transport::StreamableHttpClientTransport;

    let (client, tls) = crate::tls::rig_http_client()
        .map_err(|_| ConnectError::Failure(McpFailure::ProtocolError))?;
    let mut config = StreamableHttpClientTransportConfig::with_uri(http.url.clone())
        .custom_headers(headers_of(request, http)?);
    let outcome = match http.auth {
        McpAuth::None | McpAuth::Bearer => {
            if http.auth == McpAuth::Bearer {
                config = config.auth_header(secret(request, BEARER_SLOT)?);
            }
            let transport = StreamableHttpClientTransport::with_client(client, config);
            rmcp::serve_client(request.client.clone(), transport).await
        }
        McpAuth::Oauth2 => {
            let manager = super::oauth::authorized_manager(request, http, client.clone()).await?;
            let transport = StreamableHttpClientTransport::with_client(
                rmcp::transport::AuthClient::new(client, manager),
                config,
            );
            rmcp::serve_client(request.client.clone(), transport).await
        }
    };
    outcome.map_err(|error| classify(&error, false, http.auth, Some(&tls)))
}

// ---------------------------------------------------------------------------
// Failure classes (MCS-FR-JNXV)
// ---------------------------------------------------------------------------

type HttpError = rmcp::transport::streamable_http_client::StreamableHttpError<reqwest013::Error>;

fn classify_reqwest(error: &reqwest013::Error) -> McpFailure {
    if error.is_timeout() {
        McpFailure::TimedOut
    } else {
        McpFailure::Unreachable
    }
}

fn classify_auth(error: &rmcp::transport::AuthError) -> ConnectError {
    use rmcp::transport::AuthError;
    match error {
        AuthError::AuthorizationRequired | AuthError::TokenRefreshRejected(_) => {
            ConnectError::NeedsSignIn
        }
        AuthError::HttpError(error) => ConnectError::Failure(classify_reqwest(error)),
        _ => ConnectError::Failure(McpFailure::OauthFailed),
    }
}

/// MCS-FR-JNXV: the failure class of an error of a connection attempt. The
/// error itself is never logged or shown: it can hold a URL or a header.
pub fn classify(
    error: &(dyn std::error::Error + 'static),
    stdio: bool,
    auth: McpAuth,
    tls: Option<&crate::tls::TlsRecord>,
) -> ConnectError {
    if tls.is_some_and(|record| record.take().is_some()) {
        return ConnectError::Failure(McpFailure::TlsUntrusted);
    }
    let closed = if stdio { McpFailure::ProcessExited } else { McpFailure::Unreachable };
    let mut current: Option<&(dyn std::error::Error + 'static)> = Some(error);
    while let Some(error) = current {
        if let Some(http) = error.downcast_ref::<HttpError>() {
            use rmcp::transport::streamable_http_client::StreamableHttpError as E;
            match http {
                E::AuthRequired(_) if auth == McpAuth::Oauth2 => return ConnectError::NeedsSignIn,
                E::AuthRequired(_) | E::InsufficientScope(_) => {
                    return ConnectError::Failure(McpFailure::Rejected);
                }
                E::HttpStatus(status) if matches!(status.status, 401 | 403) => {
                    return ConnectError::Failure(McpFailure::Rejected);
                }
                E::Client(error) => return ConnectError::Failure(classify_reqwest(error)),
                // A client without auth reports a refused request as text that
                // starts with its status. Only the status is read.
                E::UnexpectedServerResponse(text)
                    if text.starts_with("HTTP 401") || text.starts_with("HTTP 403") =>
                {
                    return if auth == McpAuth::Oauth2 {
                        ConnectError::NeedsSignIn
                    } else {
                        ConnectError::Failure(McpFailure::Rejected)
                    };
                }
                E::Auth(error) => return classify_auth(error),
                _ => {}
            }
        }
        if let Some(error) = error.downcast_ref::<rmcp::transport::AuthError>() {
            return classify_auth(error);
        }
        if let Some(error) = error.downcast_ref::<reqwest013::Error>() {
            return ConnectError::Failure(classify_reqwest(error));
        }
        if let Some(error) = error.downcast_ref::<rmcp::service::ClientInitializeError>() {
            use rmcp::service::ClientInitializeError as E;
            match error {
                E::ConnectionClosed(_) => return ConnectError::Failure(closed),
                // The transport error is a field, not a source, of this variant.
                E::TransportError { error, .. } => {
                    current = Some(error as &(dyn std::error::Error + 'static));
                    continue;
                }
                _ => {}
            }
        }
        if let Some(error) = error.downcast_ref::<rmcp::ServiceError>() {
            match error {
                rmcp::ServiceError::TransportClosed => return ConnectError::Failure(closed),
                rmcp::ServiceError::Timeout { .. } => {
                    return ConnectError::Failure(McpFailure::TimedOut);
                }
                rmcp::ServiceError::TransportSend(error) => {
                    current = Some(error as &(dyn std::error::Error + 'static));
                    continue;
                }
                _ => {}
            }
        }
        if let Some(error) = error.downcast_ref::<std::io::Error>() {
            use std::io::ErrorKind as K;
            return ConnectError::Failure(match error.kind() {
                K::NotFound if stdio => McpFailure::CommandNotFound,
                K::TimedOut => McpFailure::TimedOut,
                K::BrokenPipe | K::UnexpectedEof | K::ConnectionReset | K::ConnectionAborted => {
                    closed
                }
                K::ConnectionRefused if !stdio => McpFailure::Unreachable,
                _ => McpFailure::ProtocolError,
            });
        }
        current = error.source();
    }
    ConnectError::Failure(McpFailure::ProtocolError)
}
