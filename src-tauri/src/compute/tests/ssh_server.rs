//! An SSH server on this computer: it runs each `exec` in `sh`, and it serves
//! reverse tunnels, as the server of a machine does.

use std::process::Stdio;
use std::sync::{Arc, Mutex};

use russh::keys::PublicKey;
use russh::server::{self, Auth, ChannelOpenHandle, Msg, Session};
use russh::{Channel, ChannelId, ChannelMsg};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::compute::keys;

pub(super) struct TestServer {
    pub(super) port: u16,
    pub(super) fingerprint: String,
    /// The line of the host key.
    pub(super) public: String,
    /// The users that reached authentication.
    pub(super) logins: Arc<Mutex<Vec<String>>>,
    /// The commands that the login shell got.
    pub(super) commands: Arc<Mutex<Vec<String>>>,
    /// The connections break at this moment, as those of a lost network do.
    pub(super) breaks: Arc<Mutex<Option<Break>>>,
    pub(super) tailnet: Arc<Mutex<Option<Tailnet>>>,
    /// The keys that one connection can offer. The server ends it after them.
    pub(super) most_keys: Arc<Mutex<Option<usize>>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Break {
    InTheSignIn,
    InACommand,
}

/// What the server says to a user of its tailnet.
#[derive(Clone)]
pub(super) enum Tailnet {
    Accepts,
    Refuses(&'static str),
}

struct Handler {
    most_keys: Arc<Mutex<Option<usize>>>,
    offered: usize,
    tailnet: Arc<Mutex<Option<Tailnet>>>,
    breaks: Arc<Mutex<Option<Break>>>,
    accepted: PublicKey,
    logins: Arc<Mutex<Vec<String>>>,
    commands: Arc<Mutex<Vec<String>>>,
    channels: std::collections::HashMap<ChannelId, Channel<Msg>>,
}

impl server::Handler for Handler {
    type Error = russh::Error;

    async fn authentication_banner(&mut self) -> Result<Option<String>, Self::Error> {
        Ok(match self.tailnet.lock().unwrap().clone() {
            Some(Tailnet::Refuses(banner)) => Some(banner.to_string()),
            _ => None,
        })
    }

    async fn auth_none(&mut self, _user: &str) -> Result<Auth, Self::Error> {
        Ok(match *self.tailnet.lock().unwrap() {
            Some(Tailnet::Accepts) => Auth::Accept,
            _ => Auth::reject(),
        })
    }

    async fn auth_publickey(
        &mut self,
        user: &str,
        key: server::VerifiedPublicKey<'_>,
    ) -> Result<Auth, Self::Error> {
        self.logins.lock().unwrap().push(user.to_string());
        if *self.breaks.lock().unwrap() == Some(Break::InTheSignIn) {
            return Err(russh::Error::Disconnect);
        }
        if key.public_key.key_data() == self.accepted.key_data() {
            return Ok(Auth::Accept);
        }
        self.offered += 1;
        if self.most_keys.lock().unwrap().is_some_and(|most| self.offered >= most) {
            return Err(russh::Error::Disconnect);
        }
        Ok(Auth::reject())
    }

    async fn channel_open_session(
        &mut self,
        channel: Channel<Msg>,
        reply: ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        self.channels.insert(channel.id(), channel);
        reply.accept().await;
        Ok(())
    }

    async fn channel_open_direct_tcpip(
        &mut self,
        channel: Channel<Msg>,
        host: &str,
        port: u32,
        _originator: &str,
        _originator_port: u32,
        reply: ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        let mut socket = tokio::net::TcpStream::connect((host, port as u16)).await?;
        reply.accept().await;
        tokio::spawn(async move {
            let mut stream = channel.into_stream();
            let _ = tokio::io::copy_bidirectional(&mut socket, &mut stream).await;
        });
        Ok(())
    }

    async fn exec_request(
        &mut self,
        id: ChannelId,
        data: &[u8],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        let Some(channel) = self.channels.remove(&id) else {
            return Ok(());
        };
        if *self.breaks.lock().unwrap() == Some(Break::InACommand) {
            // The command reads nothing, so the sender waits for room.
            session.channel_success(id)?;
            let handle = session.handle();
            tokio::spawn(async move {
                let _channel = channel;
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                let _ = handle
                    .disconnect(russh::Disconnect::ByApplication, String::new(), String::new())
                    .await;
            });
            return Ok(());
        }
        session.channel_success(id)?;
        let script = String::from_utf8_lossy(data).into_owned();
        self.commands.lock().unwrap().push(script.clone());
        tokio::spawn(run(channel, script));
        Ok(())
    }

    async fn tcpip_forward(
        &mut self,
        _address: &str,
        port: &mut u32,
        session: &mut Session,
    ) -> Result<bool, Self::Error> {
        let Ok(listener) = tokio::net::TcpListener::bind(("127.0.0.1", *port as u16)).await else {
            return Ok(false);
        };
        let (handle, port) = (session.handle(), *port);
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let Ok(channel) =
                    handle.channel_open_forwarded_tcpip("127.0.0.1", port, "127.0.0.1", 1).await
                else {
                    break;
                };
                tokio::spawn(async move {
                    let mut stream = channel.into_stream();
                    let _ = tokio::io::copy_bidirectional(&mut socket, &mut stream).await;
                });
            }
        });
        Ok(true)
    }
}

async fn run(channel: Channel<Msg>, script: String) {
    let mut child = tokio::process::Command::new("sh")
        .args(["-c", &script])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("sh");
    let mut stdin = child.stdin.take();
    let mut stdout = child.stdout.take().expect("piped");
    let mut stderr = child.stderr.take().expect("piped");
    let (mut read, write) = channel.split();
    tokio::spawn(async move {
        while let Some(message) = read.wait().await {
            match message {
                ChannelMsg::Data { data } => {
                    if let Some(pipe) = stdin.as_mut() {
                        let _ = pipe.write_all(&data).await;
                    }
                }
                ChannelMsg::Eof => stdin = None,
                _ => {}
            }
        }
    });
    let mut out = Vec::new();
    let mut err = Vec::new();
    let _ = tokio::join!(stdout.read_to_end(&mut out), stderr.read_to_end(&mut err));
    let status = child.wait().await.expect("wait").code().unwrap_or(255) as u32;
    let _ = write.data_bytes(out).await;
    let _ = write.extended_data_bytes(1, err).await;
    let _ = write.exit_status(status).await;
    let _ = write.eof().await;
    let _ = write.close().await;
}

/// Start a server that accepts the client key `accepted`.
pub(super) async fn start(accepted: &str) -> TestServer {
    let host = keys::generate("test-host").unwrap();
    let host_key = keys::decode(host.private.expose(), None).unwrap();
    let fingerprint = keys::fingerprint_of_line(&host.public).unwrap();
    let accepted = PublicKey::from_openssh(accepted).unwrap();
    let mut config = server::Config::default();
    config.keys = vec![host_key];
    config.auth_rejection_time = std::time::Duration::ZERO;
    config.auth_rejection_time_initial = Some(std::time::Duration::ZERO);
    let config = Arc::new(config);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let logins = Arc::new(Mutex::new(Vec::new()));
    let seen = logins.clone();
    let commands = Arc::new(Mutex::new(Vec::new()));
    let heard = commands.clone();
    let breaks = Arc::new(Mutex::new(None));
    let when = breaks.clone();
    let tailnet = Arc::new(Mutex::new(None));
    let known = tailnet.clone();
    let most_keys = Arc::new(Mutex::new(None));
    let most = most_keys.clone();
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let handler = Handler {
                accepted: accepted.clone(),
                logins: seen.clone(),
                commands: heard.clone(),
                breaks: when.clone(),
                tailnet: known.clone(),
                most_keys: most.clone(),
                offered: 0,
                channels: Default::default(),
            };
            let config = config.clone();
            tokio::spawn(async move {
                if let Ok(session) = server::run_stream(config, stream, handler).await {
                    let _ = session.await;
                }
            });
        }
    });
    let public = host.public;
    TestServer { port, fingerprint, public, logins, commands, breaks, tailnet, most_keys }
}
