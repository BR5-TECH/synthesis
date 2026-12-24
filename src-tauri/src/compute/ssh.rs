//! The SSH client of the application (CPV-FR-ONEP, CPV-FR-MISM). No system
//! `ssh` binary is used.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine as _;
use russh::client::{self, Handle};
use russh::keys::{PrivateKeyWithHashAlg, PublicKeyOrCertificate};
use russh::{Channel, ChannelMsg};
use tokio::io::AsyncReadExt;

use super::keys;
use super::shell::{Input, OutputSink, RemoteShell, ShellFuture, Tunnel};
use super::{
    ComputeError, ERR_HOST_KEY_MISMATCH, ERR_HOST_KEY_UNCONFIRMED, ERR_SSH_AUTH,
    ERR_SSH_UNREACHABLE,
};
use crate::agentic::SecretString;

/// How long one connection attempt can take.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
/// How often a silent connection is probed, and after how many silent probes it
/// is lost.
const KEEPALIVE: Duration = Duration::from_secs(15);
const KEEPALIVE_MAX: usize = 4;

/// Where and as whom to connect.
#[derive(Clone)]
pub struct SshTarget {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub private_key: Arc<SecretString>,
    pub passphrase: Option<Arc<SecretString>>,
    /// The pinned host key. `None` connects no further than the fingerprint.
    pub fingerprint: Option<String>,
}

/// What the key exchange saw.
#[derive(Clone, Default)]
struct Seen(Arc<Mutex<Option<String>>>);

struct ClientHandler {
    expected: Option<String>,
    seen: Seen,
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
        let fingerprint = keys::fingerprint(key);
        if let Ok(mut seen) = self.seen.0.lock() {
            *seen = Some(fingerprint.clone());
        }
        Ok(self.expected.as_deref() == Some(fingerprint.as_str()))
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
}

/// The result of a connection attempt that reached the key exchange.
pub async fn connect(target: &SshTarget) -> Result<SshShell, (ComputeError, Option<String>)> {
    let key = keys::decode(
        target.private_key.expose(),
        target.passphrase.as_deref().map(SecretString::expose),
    )
    .map_err(|error| (error, None))?;
    let seen = Seen::default();
    let forwards = Forwards::default();
    let handler = ClientHandler {
        expected: target.fingerprint.clone(),
        seen: seen.clone(),
        forwards: forwards.clone(),
    };
    let mut config = client::Config::default();
    config.keepalive_interval = Some(KEEPALIVE);
    config.keepalive_max = KEEPALIVE_MAX;
    let config = Arc::new(config);
    let address = (target.host.as_str(), target.port);
    let connected =
        tokio::time::timeout(CONNECT_TIMEOUT, client::connect(config, address, handler)).await;
    let found = seen.0.lock().ok().and_then(|seen| seen.clone());
    let unreachable = || {
        ComputeError::new(
            ERR_SSH_UNREACHABLE,
            format!(
                "No SSH connection to {}:{}. Check the host and the network.",
                target.host, target.port
            ),
        )
    };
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
                (Some(found), Some(expected)) if found != expected => ComputeError::new(
                    ERR_HOST_KEY_MISMATCH,
                    "The host key differs from the confirmed one. Check the host before you confirm the new key.",
                ),
                _ => unreachable(),
            };
            return Err((error, found));
        }
    };
    let refused = || {
        ComputeError::new(
            ERR_SSH_AUTH,
            format!("The host refused the key of the user \"{}\".", target.user),
        )
    };
    let hash = handle.best_supported_rsa_hash().await.ok().flatten().flatten();
    let authenticated = tokio::time::timeout(
        CONNECT_TIMEOUT,
        handle
            .authenticate_publickey(&target.user, PrivateKeyWithHashAlg::new(Arc::new(key), hash)),
    )
    .await;
    match authenticated {
        Ok(Ok(result)) if result.success() => Ok(SshShell { handle: Arc::new(handle), forwards }),
        Ok(Ok(_)) => Err((refused(), found)),
        _ => Err((unreachable(), found)),
    }
}

fn lost() -> ComputeError {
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
                        let count = reader.read(&mut buffer).await.map_err(|_| lost())?;
                        if count == 0 {
                            break;
                        }
                        write.data_bytes(buffer[..count].to_vec()).await.map_err(|_| lost())?;
                    }
                }
            }
            write.eof().await.map_err(|_| lost())?;
            Ok::<(), ComputeError>(())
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
        // A script can end before it reads all of its input, so a failed
        // write alone does not decide the result.
        let (_, status) = tokio::join!(send, receive);
        status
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
