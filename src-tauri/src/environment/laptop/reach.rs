//! The two ways to a service: a tunnel through SSH, and a direct connection on
//! one network (RNC-FR-WAYS, RNC-FR-SSHX, RNC-FR-TLSM).

use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;

use super::record::Endpoint;
pub use crate::compute::host_keys::{look, KeyHost, Refused};
use crate::compute::login::Asks;
use crate::compute::shell::{RemoteShell, ShellFuture};
use crate::compute::{
    ComputeError, ERR_HOST_KEY_MISMATCH, ERR_HOST_KEY_UNCONFIRMED, ERR_SSH_APPROVAL, ERR_SSH_AUTH,
};
use crate::environment::link::{Greeted, LinkError};
use crate::environment::tls::{self, Identity};
use crate::global_settings::GlobalSettingsStore;

/// RNC-FR-WAYS: how long `automatic` waits for the direct connection.
const DIRECT_FIRST_LIMIT: Duration = Duration::from_secs(3);
const DIRECT_LIMIT: Duration = Duration::from_secs(15);

pub use crate::environment::link::ERR_IDENTITY;

pub type Reader = Box<dyn AsyncRead + Send + Unpin>;
pub type Writer = Box<dyn AsyncWrite + Send + Unpin>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Transport {
    Ssh,
    Direct,
}

/// Why there is no connection.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Failure {
    pub code: String,
    pub message: String,
    /// RNC-FR-FAIL: only the author can correct it, so no further try is made.
    pub fatal: bool,
    /// The host key that the author can confirm.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
    /// RNC-FR-VOKH: the SSH host that the key is of.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key_host: Option<KeyHost>,
    /// CPV-FR-DKZE: the author knows another key of that host.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub key_differs: bool,
}

impl Failure {
    pub fn new(code: &str, message: impl Into<String>, fatal: bool) -> Self {
        Self {
            code: code.to_string(),
            message: message.into(),
            fatal,
            fingerprint: None,
            key_host: None,
            key_differs: false,
        }
    }
}

impl From<ComputeError> for Failure {
    fn from(error: ComputeError) -> Self {
        let by_author = [
            ERR_HOST_KEY_MISMATCH,
            ERR_HOST_KEY_UNCONFIRMED,
            ERR_SSH_AUTH,
            ERR_SSH_APPROVAL,
            crate::compute::ERR_SSH_KEY_LOCKED,
            crate::compute::ERR_PROVIDER_INVALID,
            crate::compute::ERR_PROVIDER_MISSING,
            crate::compute::ERR_VAULT,
        ];
        Self::new(error.code, error.message.clone(), by_author.contains(&error.code))
    }
}

impl From<LinkError> for Failure {
    fn from(error: LinkError) -> Self {
        // What the service refuses, it refuses again.
        let fatal = error.code != crate::environment::link::ERR_UNREACHABLE;
        Self::new(&error.code, error.message, fatal)
    }
}

/// A connection to a computer on which programs run.
pub trait Machine: RemoteShell {
    /// Run a program and join its standard streams.
    fn join<'a>(
        &'a self,
        script: &'a str,
    ) -> ShellFuture<'a, Result<(Reader, Writer), ComputeError>>;

    /// The host as the author entered it (RNC-FR-STAT).
    fn address(&self) -> String {
        String::new()
    }
}

impl Machine for crate::compute::ssh::SshShell {
    fn join<'a>(
        &'a self,
        script: &'a str,
    ) -> ShellFuture<'a, Result<(Reader, Writer), ComputeError>> {
        Box::pin(async move {
            let stream = crate::compute::ssh::SshShell::join(self, script).await?;
            let (reader, writer) = tokio::io::split(stream);
            Ok((Box::new(reader) as Reader, Box::new(writer) as Writer))
        })
    }

    fn address(&self) -> String {
        self.host.clone()
    }
}

/// Opens the SSH hosts for an author who looks at the connection. A test has one
/// that uses this computer.
pub trait Machines: Send + Sync {
    fn open<'a>(
        &'a self,
        app: &'a crate::runtime::AppHandle,
        host: &'a str,
        asks: Asks<'a>,
    ) -> ShellFuture<'a, Result<Arc<dyn Machine>, Failure>>;
}

/// The SSH hosts of the compute providers of this laptop.
pub struct SshMachines;

impl Machines for SshMachines {
    fn open<'a>(
        &'a self,
        app: &'a crate::runtime::AppHandle,
        host: &'a str,
        asks: Asks<'a>,
    ) -> ShellFuture<'a, Result<Arc<dyn Machine>, Failure>> {
        use tauri::Manager;
        Box::pin(async move {
            let manager = crate::compute::commands::manager(app).ok_or_else(|| {
                Failure::new("environment_failed", "The SSH hosts cannot be read.", true)
            })?;
            let settings = app.state::<GlobalSettingsStore>();
            let known = crate::compute::known_hosts::text();
            match look(&manager, &settings, host, &known, asks).await {
                Ok(shell) => Ok(Arc::new(shell) as Arc<dyn Machine>),
                Err(Refused { error, question: None }) => Err(error.into()),
                Err(Refused { error, question: Some(question) }) => Err(Failure {
                    fingerprint: Some(question.fingerprint),
                    key_host: Some(question.host),
                    key_differs: question.differs,
                    ..error.into()
                }),
            }
        })
    }
}

/// A connection that is ready to serve.
pub struct Opened {
    pub greeted: Greeted<Reader>,
    pub transport: Transport,
    /// The host or the address that answered (RNC-FR-STAT).
    pub address: String,
    /// The SSH connection lives as long as the stream through it.
    pub machine: Option<Arc<dyn Machine>>,
}

enum Missed {
    Unreachable,
    OtherIdentity,
}

async fn direct_to(
    address: &str,
    port: u16,
    config: Arc<rustls::ClientConfig>,
) -> Result<(Reader, Writer), Missed> {
    let stream = TcpStream::connect((address, port)).await.map_err(|_| Missed::Unreachable)?;
    let _ = stream.set_nodelay(true);
    let connector = tokio_rustls::TlsConnector::from(config);
    let stream = connector.connect(tls::server_name(), stream).await.map_err(|error| {
        let inner = error.get_ref().and_then(|inner| inner.downcast_ref::<rustls::Error>());
        match inner {
            Some(rustls::Error::InvalidCertificate(_)) => Missed::OtherIdentity,
            _ => Missed::Unreachable,
        }
    })?;
    let (reader, writer) = tokio::io::split(stream);
    Ok((Box::new(reader), Box::new(writer)))
}

/// Try each address at the same time. The answer has the one that is used.
/// `first` is true where SSH can follow.
pub async fn direct(
    addresses: &[Endpoint],
    environment: &str,
    identity: &Identity,
    first: bool,
) -> Result<(Reader, Writer, String), Failure> {
    let config = tls::laptop_config(identity, environment)
        .map_err(|message| Failure::new("environment_failed", message, true))?;
    let mut tries = tokio::task::JoinSet::new();
    for (address, port) in addresses.iter().cloned() {
        let config = config.clone();
        tries.spawn(async move {
            let (reader, writer) = direct_to(&address, port, config).await?;
            Ok((reader, writer, address))
        });
    }
    let mut other = false;
    let limit = if first { DIRECT_FIRST_LIMIT } else { DIRECT_LIMIT };
    let found = tokio::time::timeout(limit, async {
        while let Some(tried) = tries.join_next().await {
            match tried {
                Ok(Ok(stream)) => return Some(stream),
                Ok(Err(Missed::OtherIdentity)) => other = true,
                _ => {}
            }
        }
        None
    })
    .await;
    if let Ok(Some(stream)) = found {
        return Ok(stream);
    }
    // TSC-FR-FTCF. SSH does not wait for a reason that nobody reads.
    let hosts: Vec<&str> = addresses.iter().map(|(host, _)| host.as_str()).collect();
    let why = match first || other {
        true => None,
        false => crate::tailscale::why_unreachable(&hosts).await,
    };
    Err(match other {
        // RNC-FR-TLSM.
        true => Failure::new(
            ERR_IDENTITY,
            "Another service answered at the address of this environment. Its identity does not agree, so nothing was sent to it.",
            true,
        ),
        false => Failure::new(
            crate::environment::link::ERR_UNREACHABLE,
            format!("The environment did not answer on the network. {}", why.unwrap_or_default())
                .trim_end(),
            false,
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // RNC-FR-FAIL: only a failure that the author must correct ends the tries. A
    // host that sleeps, or a network that is gone, does not.
    #[test]
    fn the_tries_end_only_where_the_author_must_act() {
        let compute = |code| Failure::from(ComputeError { code, message: String::new() });
        for (code, fatal) in [
            (crate::compute::ERR_SSH_UNREACHABLE, false),
            (crate::compute::ERR_SSH_AGENT, false),
            (ERR_SSH_AUTH, true),
            (ERR_SSH_APPROVAL, true),
            (ERR_HOST_KEY_MISMATCH, true),
            (ERR_HOST_KEY_UNCONFIRMED, true),
        ] {
            assert_eq!(compute(code).fatal, fatal, "{code}");
        }
        for (code, fatal) in [
            (crate::environment::link::ERR_UNREACHABLE, false),
            (ERR_IDENTITY, true),
            ("laptop_not_paired", true),
        ] {
            assert_eq!(Failure::from(LinkError::new(code, "")).fatal, fatal, "{code}");
        }
    }
}
