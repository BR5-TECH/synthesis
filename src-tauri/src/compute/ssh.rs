//! The SSH client of the application (CPV-FR-ONEP, CPV-FR-MISM). No system
//! `ssh` binary is used.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine as _;
use russh::client::{self, Handle};
use russh::keys::PublicKeyOrCertificate;
use russh::{Channel, ChannelMsg};
use tokio::io::AsyncReadExt;

use super::keys::{self, HostKey};
use super::login::{self, Asks};
use super::proxy::Proxy;
use super::shell::{Input, OutputSink, RemoteShell, ShellFuture, Tunnel};
use super::{ComputeError, ERR_HOST_KEY_MISMATCH, ERR_HOST_KEY_UNCONFIRMED, ERR_SSH_UNREACHABLE};
use crate::agentic::SecretString;

/// How long one connection attempt can take.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
/// How often a silent connection is probed, and after how many silent probes it
/// is lost.
const KEEPALIVE: Duration = Duration::from_secs(15);
const KEEPALIVE_MAX: usize = 4;

/// How the host knows the author (RNC-FR-SSHA).
#[derive(Clone)]
pub enum SignIn {
    Key {
        private: Arc<SecretString>,
        passphrase: Option<Arc<SecretString>>,
    },
    /// CPV-FR-WQZD: each key that this computer has.
    Automatic(Arc<Automatic>),
    /// The SSH agent of this computer signs.
    Agent,
    /// CPV-FR-MVJK: the host knows the author from the tailnet.
    Tailscale,
}

/// Where the keys of an automatic sign-in are. They are read at each use.
#[derive(Default)]
pub struct Automatic {
    /// The key file of the record, which comes before the agent.
    pub own_file: Option<String>,
    pub uses_agent: bool,
    /// The usual key files, which come after it.
    pub files: Vec<String>,
    pub passphrase: Option<SecretString>,
}

/// Where and as whom to connect.
#[derive(Clone)]
pub struct SshTarget {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub sign_in: SignIn,
    /// RNC-FR-SSHA: the host that the connection goes through.
    pub jump: Option<Arc<SshTarget>>,
    /// CPV-FR-JXME: the program that carries the connection.
    pub proxy_command: Option<String>,
    /// The pinned host key. `None` connects no further than the fingerprint.
    pub fingerprint: Option<String>,
}

/// What the key exchange saw.
#[derive(Clone, Default)]
struct Seen(Arc<Mutex<Option<HostKey>>>);

pub struct ClientHandler {
    expected: Option<String>,
    seen: Seen,
    banner: login::Banner,
    /// The local port each reverse tunnel reaches, by the remote port.
    forwards: Forwards,
}

type Forwards = Arc<Mutex<std::collections::HashMap<u32, u16>>>;

impl client::Handler for ClientHandler {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        server_key: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        let PublicKeyOrCertificate::PublicKey { key, .. } = server_key else {
            return Ok(false);
        };
        let key = keys::host_key(key);
        let agrees = self.expected.as_deref() == Some(key.fingerprint.as_str());
        if let Ok(mut seen) = self.seen.0.lock() {
            *seen = Some(key);
        }
        Ok(agrees)
    }

    /// The key of the host agrees here already, because the sign-in comes after
    /// the key exchange.
    async fn auth_banner(
        &mut self,
        banner: &str,
        _session: &mut client::Session,
    ) -> Result<(), Self::Error> {
        self.banner.heard(banner);
        Ok(())
    }

    async fn server_channel_open_forwarded_tcpip(
        &mut self,
        channel: Channel<client::Msg>,
        _connected_address: &str,
        connected_port: u32,
        _originator_address: &str,
        _originator_port: u32,
        reply: russh::client::ChannelOpenHandle,
        _session: &mut client::Session,
    ) -> Result<(), Self::Error> {
        let local = self.forwards.lock().ok().and_then(|map| map.get(&connected_port).copied());
        let Some(local) = local else {
            reply.reject(russh::ChannelOpenFailure::AdministrativelyProhibited).await;
            return Ok(());
        };
        reply.accept().await;
        tokio::spawn(async move {
            let Ok(mut socket) = tokio::net::TcpStream::connect(("127.0.0.1", local)).await else {
                return;
            };
            let mut stream = channel.into_stream();
            let _ = tokio::io::copy_bidirectional(&mut socket, &mut stream).await;
        });
        Ok(())
    }
}

/// One authenticated connection.
pub struct SshShell {
    handle: Arc<Handle<ClientHandler>>,
    forwards: Forwards,
    /// What carries this connection.
    _carrier: Carrier,
    /// The host that the author entered.
    pub host: String,
}

/// What a connection goes through. It ends with the connection.
enum Carrier {
    Network,
    Jump(#[allow(dead_code)] Box<SshShell>),
    Proxy(#[allow(dead_code)] Proxy),
}

/// What became of the input of a script.
enum Sent {
    Whole,
    /// This computer could not read the rest of it.
    InPart,
}

/// Why no connection stands, and the key that the host showed. The key of a jump
/// host is not there, because it is not the one of the target.
type ConnectError = (ComputeError, Option<HostKey>);

/// CPV-FR-HVXK: the connections of one sign-in that offers each key.
const MOST_SIGN_INS: usize = 5;

/// The result of a connection attempt that reached the key exchange. Nobody
/// looks at this connection, so it waits for no approval (CPV-FR-SBLD).
pub async fn connect(target: &SshTarget) -> Result<SshShell, ConnectError> {
    connect_for(target, None).await
}

/// [`connect`] for an author who looks at it. `asks` gets the address where the
/// author approves the connection (CPV-FR-CLDC).
pub async fn connect_for(
    target: &SshTarget,
    asks: Option<Asks<'_>>,
) -> Result<SshShell, ConnectError> {
    let mut offered = login::Offered::default();
    let mut tries = 1;
    loop {
        let connected = connect_once(target, asks, &mut offered).await;
        match &connected {
            // The host took some keys and ended the connection. The next one gets
            // the keys that are left.
            Err(_) if offered.take_cut() && tries < MOST_SIGN_INS => tries += 1,
            _ => return connected,
        }
    }
}

async fn connect_once(
    target: &SshTarget,
    asks: Option<Asks<'_>>,
    offered: &mut login::Offered,
) -> Result<SshShell, ConnectError> {
    let key = match &target.sign_in {
        SignIn::Key { private, passphrase } => {
            let passphrase = passphrase.as_deref().map(SecretString::expose);
            Some(keys::decode(private.expose(), passphrase).map_err(|error| (error, None))?)
        }
        SignIn::Automatic(_) | SignIn::Agent | SignIn::Tailscale => None,
    };
    let mut carrier = match (&target.jump, &target.proxy_command) {
        // The fingerprint of the jump host is not the one that the caller asks for.
        (Some(jump), _) => Carrier::Jump(Box::new(
            Box::pin(connect_for(jump, asks))
                .await
                .map_err(|(error, _)| (jump_failed(jump, error), None))?,
        )),
        (None, Some(command)) => {
            Carrier::Proxy(Proxy::start(command, target).await.map_err(|error| (error, None))?)
        }
        (None, None) => Carrier::Network,
    };
    let seen = Seen::default();
    let forwards = Forwards::default();
    let banner = login::Banner::default();
    let handler = ClientHandler {
        expected: target.fingerprint.clone(),
        seen: seen.clone(),
        banner: banner.clone(),
        forwards: forwards.clone(),
    };
    let mut config = client::Config::default();
    config.keepalive_interval = Some(KEEPALIVE);
    config.keepalive_max = KEEPALIVE_MAX;
    // A small message must not wait for the acknowledgement of the one before.
    config.nodelay = true;
    let config = Arc::new(config);
    let connected = tokio::time::timeout(CONNECT_TIMEOUT, async {
        match &mut carrier {
            Carrier::Network => {
                client::connect(config, (target.host.as_str(), target.port), handler).await
            }
            Carrier::Jump(jump) => {
                let channel = jump
                    .handle
                    .channel_open_direct_tcpip(
                        target.host.as_str(),
                        u32::from(target.port),
                        "127.0.0.1",
                        0,
                    )
                    .await?;
                client::connect_stream(config, channel.into_stream(), handler).await
            }
            Carrier::Proxy(proxy) => client::connect_stream(config, proxy.stream()?, handler).await,
        }
    })
    .await;
    let found = seen.0.lock().ok().and_then(|seen| seen.clone());
    let mut handle = match connected {
        Ok(Ok(handle)) => handle,
        // CPV-FR-HKEY / CPV-FR-MISM: the key check ended the connection before
        // any authentication.
        _ => {
            let error = match (&found, &target.fingerprint) {
                (Some(_), None) => ComputeError::new(
                    ERR_HOST_KEY_UNCONFIRMED,
                    "Confirm the host key fingerprint in Global settings, in the Compute section.",
                ),
                (Some(found), Some(expected)) if &found.fingerprint != expected => ComputeError::new(
                    ERR_HOST_KEY_MISMATCH,
                    "The host key differs from the confirmed one. Check the host before you confirm the new key.",
                ),
                _ => unreachable(target, &mut carrier).await,
            };
            return Err((error, found));
        }
    };
    let signed_in = login::sign_in(&mut handle, target, key, &banner, asks, offered).await;
    match signed_in {
        Ok(true) => Ok(SshShell {
            handle: Arc::new(handle),
            forwards,
            _carrier: carrier,
            host: target.host.clone(),
        }),
        Ok(false) => Err((login::refused(target, &banner, offered), found)),
        Err(error) => Err((error, found)),
    }
}

/// Why no connection stands, with the cause where this computer knows one.
async fn unreachable(target: &SshTarget, carrier: &mut Carrier) -> ComputeError {
    let message = format!(
        "No SSH connection to {}:{}. Check the host and the network.",
        target.host, target.port
    );
    // CPV-FR-KZJA.
    if let Carrier::Proxy(proxy) = carrier {
        if let Some(said) = proxy.why_it_ended().await {
            return ComputeError::new(ERR_SSH_UNREACHABLE, said);
        }
    }
    match (carrier, crate::tailscale::why_unreachable(&[&target.host]).await) {
        (Carrier::Proxy(_), None) => ComputeError::new(
            ERR_SSH_UNREACHABLE,
            format!("{message} The connection goes through the proxy command."),
        ),
        (Carrier::Network | Carrier::Proxy(_), Some(why)) => ComputeError::new(
            ERR_SSH_UNREACHABLE,
            format!("No SSH connection to {}. {why}", target.host),
        ),
        _ => ComputeError::new(ERR_SSH_UNREACHABLE, message),
    }
}

fn jump_failed(jump: &SshTarget, error: ComputeError) -> ComputeError {
    ComputeError::new(error.code, format!("The jump host {}: {}", jump.host, error.message))
}

pub(super) fn lost() -> ComputeError {
    ComputeError::new(ERR_SSH_UNREACHABLE, "The SSH connection to the machine was lost.")
}

/// The command that the login shell of the user runs, so that `sh` runs
/// `script`. The words the login shell reads hold no quote, no new line, no
/// backslash, and no `!`, so `sh`, `fish`, and `csh` read them as they are.
fn with_sh(script: &str) -> String {
    let encoded = base64::engine::general_purpose::STANDARD.encode(script);
    format!(r#"exec sh -c 'eval "$(printf %s {encoded} | base64 -d)"'"#)
}

impl SshShell {
    /// RNC-FR-SSHX: run a program and join its standard streams. It ends with
    /// the returned stream.
    pub async fn join(
        &self,
        script: &str,
    ) -> Result<russh::ChannelStream<client::Msg>, ComputeError> {
        let channel = self.handle.channel_open_session().await.map_err(|_| lost())?;
        channel.exec(true, with_sh(script).into_bytes()).await.map_err(|_| lost())?;
        Ok(channel.into_stream())
    }

    async fn run_inner(
        &self,
        script: &str,
        input: Input,
        sink: &mut dyn OutputSink,
    ) -> Result<u32, ComputeError> {
        let channel = self.handle.channel_open_session().await.map_err(|_| lost())?;
        channel.exec(true, with_sh(script).into_bytes()).await.map_err(|_| lost())?;
        let (mut read, write) = channel.split();
        let send = async move {
            match input {
                Input::None => {}
                Input::Bytes(bytes) => {
                    write.data_bytes(bytes).await.map_err(|_| lost())?;
                }
                Input::Reader(mut reader) => {
                    let mut buffer = vec![0u8; 64 * 1024];
                    loop {
                        // The program would wait for the rest for ever.
                        let Ok(count) = reader.read(&mut buffer).await else {
                            return Ok(Sent::InPart);
                        };
                        if count == 0 {
                            break;
                        }
                        write.data_bytes(buffer[..count].to_vec()).await.map_err(|_| lost())?;
                    }
                }
            }
            write.eof().await.map_err(|_| lost())?;
            Ok::<_, ComputeError>(Sent::Whole)
        };
        let receive = async {
            let mut status = None;
            while let Some(message) = read.wait().await {
                match message {
                    ChannelMsg::Data { data } => sink.stdout(&data),
                    ChannelMsg::ExtendedData { data, .. } => sink.stderr(&data),
                    ChannelMsg::ExitStatus { exit_status } => status = Some(exit_status),
                    ChannelMsg::ExitSignal { .. } => status = status.or(Some(255)),
                    _ => {}
                }
            }
            // A channel that closed with no status is a lost connection.
            status.ok_or_else(lost)
        };
        // A script can end before it reads all of its input, so a failed write
        // alone does not decide the result. The end of the channel does: a
        // sender that waits for its room would wait for ever (RNC-FR-RETR).
        tokio::pin!(send, receive);
        tokio::select! {
            status = &mut receive => status,
            sent = &mut send => match sent {
                Ok(Sent::InPart) => Err(ComputeError::new(
                    ERR_SSH_UNREACHABLE,
                    "A file of this computer could not be read to its end.",
                )),
                _ => receive.await,
            },
        }
    }
}

impl RemoteShell for SshShell {
    fn run<'a>(
        &'a self,
        script: &'a str,
        input: Input,
        sink: &'a mut dyn OutputSink,
    ) -> ShellFuture<'a, Result<u32, ComputeError>> {
        Box::pin(self.run_inner(script, input, sink))
    }

    fn reverse_tunnel<'a>(
        &'a self,
        local_port: u16,
        preferred: Option<u16>,
    ) -> ShellFuture<'a, Result<Tunnel, ComputeError>> {
        Box::pin(async move {
            // A port of an earlier tunnel comes first, because the agent holds
            // its URL. Then a high port of no special meaning.
            let mut random = [0u8; 2];
            let _ = getrandom::fill(&mut random);
            let first = preferred.unwrap_or(40_000 + u16::from_le_bytes(random) % 20_000);
            for port in
                [first, first.wrapping_add(1).max(40_000), first.wrapping_add(7).max(40_000)]
            {
                let wanted = u32::from(port);
                if let Ok(mut map) = self.forwards.lock() {
                    map.insert(wanted, local_port);
                }
                if self.handle.tcpip_forward("127.0.0.1", wanted).await.is_ok() {
                    return Ok(Tunnel { remote_port: port });
                }
                if let Ok(mut map) = self.forwards.lock() {
                    map.remove(&wanted);
                }
            }
            Err(ComputeError::new(
                ERR_SSH_UNREACHABLE,
                "The machine refused the reverse tunnel. Allow TCP forwarding in its SSH server.",
            ))
        })
    }
}
