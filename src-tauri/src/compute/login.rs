//! How the application signs in to an SSH host: with a key, with the SSH agent,
//! or with Tailscale SSH (RNC-FR-SSHA, CPV-FR-MVJK).

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::Duration;

use russh::client::{self, Handle};
use russh::keys::{PrivateKey, PrivateKeyWithHashAlg, PublicKey};
use tokio::sync::watch;

use super::keys::{self, FileKey};
use super::ssh::{lost, Automatic, ClientHandler, SignIn, SshTarget, CONNECT_TIMEOUT};
use super::{
    ComputeError, ERR_SSH_AGENT, ERR_SSH_APPROVAL, ERR_SSH_AUTH, ERR_SSH_KEY_LOCKED,
    ERR_SSH_UNREACHABLE,
};
use crate::agentic::SecretString;

/// CPV-FR-CLDC: how long the author has for an approval in the browser.
const APPROVAL_LIMIT: Duration = Duration::from_secs(5 * 60);
/// A host can also name an address and sign the author in at once.
const UNATTENDED_LIMIT: Duration = Duration::from_secs(2);
const LONGEST_BANNER: usize = 300;

/// Hears the address where the author approves a connection, and `None` when the
/// wait for it ends.
pub type Asks<'a> = &'a (dyn Fn(Option<&str>) + Send + Sync);

/// What a host says before the sign-in succeeds.
#[derive(Clone, Default)]
pub struct Banner {
    text: Arc<Mutex<String>>,
    address: Arc<watch::Sender<Option<String>>>,
}

impl Banner {
    pub fn heard(&self, banner: &str) {
        if let Some(address) = approval_address(banner) {
            self.address.send_replace(Some(address));
        }
        let plain = banner.split_whitespace().collect::<Vec<_>>().join(" ");
        let plain = plain.chars().filter(|c| !c.is_control()).take(LONGEST_BANNER).collect();
        *self.text.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = plain;
    }

    fn text(&self) -> String {
        self.text.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }
}

/// CPV-FR-HVXK: what a sign-in with more than one key did, over its connections.
#[derive(Default)]
pub struct Offered {
    /// The fingerprints of the keys that the host got.
    keys: HashSet<String>,
    /// A key file that needs a passphrase.
    locked: Option<String>,
    /// The host ended the connection in the sign-in, after it got a new key.
    cut: bool,
    /// CPV-FR-PZKW: no other key goes to the host now.
    only: Option<String>,
    /// The last key that the host got.
    last: Option<String>,
}

impl Offered {
    /// Whether this key is new to the host.
    fn note(&mut self, key: &PublicKey) -> bool {
        let fingerprint = keys::fingerprint(key);
        if self.only.as_ref().is_some_and(|only| *only != fingerprint) {
            return false;
        }
        self.last = Some(fingerprint.clone());
        self.keys.insert(fingerprint)
    }

    pub fn take_cut(&mut self) -> bool {
        std::mem::take(&mut self.cut)
    }
}

/// CPV-FR-PZKW: the key that each host accepted last, by its fingerprint. A newer
/// SSH server blocks an address for a time after some refused keys.
type Accepted = HashMap<(String, String, u16), String>;
static ACCEPTED: LazyLock<Mutex<Accepted>> = LazyLock::new(Mutex::default);

fn accepted_keys() -> MutexGuard<'static, Accepted> {
    ACCEPTED.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The first `https` address of a banner.
fn approval_address(banner: &str) -> Option<String> {
    let word = banner.split_whitespace().find(|word| word.starts_with("https://"))?;
    let url = url::Url::parse(word).ok()?;
    (word.len() <= 2048 && url.has_host() && url.username().is_empty() && url.password().is_none())
        .then(|| url.to_string())
}

/// The answer is whether the host accepted the author.
pub async fn sign_in(
    handle: &mut Handle<ClientHandler>,
    target: &SshTarget,
    key: Option<PrivateKey>,
    banner: &Banner,
    asks: Option<Asks<'_>>,
    offered: &mut Offered,
) -> Result<bool, ComputeError> {
    let answer = async {
        match (&target.sign_in, key) {
            (SignIn::Tailscale, _) => {
                let answer = handle.authenticate_none(&target.user).await;
                // The sentence of a lost sign-in with a key says nothing here.
                accepted(handle, answer.map_err(|_| lost())?).await.map_err(|_| lost())
            }
            (SignIn::Automatic(_) | SignIn::Agent, _) => {
                with_own_keys(handle, target, offered).await
            }
            (_, None) => Ok(false),
            (_, Some(key)) => with_key(handle, &target.user, key).await,
        }
    };
    if !matches!(target.sign_in, SignIn::Tailscale) {
        // The address of another host is a notice, and no approval. A host that
        // waits after it asks for one, whatever key it gets.
        let answer = tokio::time::timeout(CONNECT_TIMEOUT, answer).await;
        return answer.map_err(|_| match banner.text().contains(ASKS) {
            false => too_slow(&target.host),
            true => ComputeError::new(
                ERR_SSH_APPROVAL,
                format!(
                    "{} uses Tailscale SSH and asks you to approve the connection. Edit this SSH host and select Tailscale SSH as the sign-in.",
                    target.host
                ),
            ),
        })?;
    }
    with_approval(answer, &target.host, banner, asks).await
}

fn too_slow(host: &str) -> ComputeError {
    let message = format!("The SSH sign-in to {host} did not end in time.");
    ComputeError::new(ERR_SSH_UNREACHABLE, message)
}

/// CPV-FR-CLDC, CPV-FR-SBLD: wait for the answer of a host that can ask for an
/// approval in the browser.
async fn with_approval(
    answer: impl Future<Output = Result<bool, ComputeError>>,
    host: &str,
    banner: &Banner,
    asks: Option<Asks<'_>>,
) -> Result<bool, ComputeError> {
    let mut address = banner.address.subscribe();
    tokio::pin!(answer);
    let asked = tokio::select! {
        biased;
        signed_in = &mut answer => return refused_in_words(signed_in, banner),
        asked = address.wait_for(Option::is_some) => {
            asked.ok().and_then(|address| address.clone()).unwrap_or_default()
        }
        () = tokio::time::sleep(CONNECT_TIMEOUT) => return Err(too_slow(host)),
    };
    if let Some(asks) = asks {
        asks(Some(&asked));
    }
    let limit = if asks.is_some() { APPROVAL_LIMIT } else { UNATTENDED_LIMIT };
    let signed_in = tokio::time::timeout(limit, answer).await;
    if let Some(asks) = asks {
        asks(None);
    }
    match signed_in {
        Ok(signed_in) => refused_in_words(signed_in, banner),
        Err(_) => Err(ComputeError::new(
            ERR_SSH_APPROVAL,
            format!(
                "{host} asks you to approve the connection in the browser. Test this SSH host in Global settings, in the Compute section, and approve it there. Or change the rule for Tailscale SSH in your tailnet from \"check\" to \"accept\"."
            ),
        )),
    }
}

/// What the banner of Tailscale SSH says with the address of an approval, after
/// the name of the control server.
const ASKS: &str = "SSH requires an additional check";
/// What Tailscale writes before its reason.
const REFUSES: &str = "tailscale:";

/// A host of the tailnet says why it refuses the author, and then it can end the
/// connection. So that end is no fault of the network. Each other text, such as a
/// notice for each visitor, says nothing of the end.
fn refused_in_words(
    signed_in: Result<bool, ComputeError>,
    banner: &Banner,
) -> Result<bool, ComputeError> {
    match signed_in {
        Err(error) if error.code == ERR_SSH_UNREACHABLE && banner.text().starts_with(REFUSES) => {
            Ok(false)
        }
        signed_in => signed_in,
    }
}

pub fn refused(target: &SshTarget, banner: &Banner, offered: &Offered) -> ComputeError {
    let message = match (&target.sign_in, banner.text()) {
        (SignIn::Tailscale, said) => {
            let said = if said.is_empty() { said } else { format!(" The host says: {said}") };
            format!(
                "The host did not accept the user \"{}\" through Tailscale SSH. Turn on Tailscale SSH on the host, and allow this user in the rules of your tailnet.{said}",
                target.user
            )
        }
        (SignIn::Automatic(_), _) => match &offered.locked {
            // CPV-FR-HVXK.
            Some(file) => {
                let message = format!("The key file {file} needs its passphrase, and the host accepted no other key of the user \"{}\".", target.user);
                return ComputeError::new(ERR_SSH_KEY_LOCKED, message);
            }
            None if offered.keys.is_empty() => format!("This computer has no SSH key for the user \"{}\". Its SSH agent holds none, and there is no usual key file in ~/.ssh.", target.user),
            None => format!("The host refused each key of the user \"{}\". Check the user, or choose another sign-in.", target.user),
        },
        _ => format!("The host refused the key of the user \"{}\".", target.user),
    };
    ComputeError::new(ERR_SSH_AUTH, message)
}

async fn with_key(
    handle: &mut Handle<ClientHandler>,
    user: &str,
    key: PrivateKey,
) -> Result<bool, ComputeError> {
    let hash = handle.best_supported_rsa_hash().await.ok().flatten().flatten();
    let key = PrivateKeyWithHashAlg::new(Arc::new(key), hash);
    let answer = handle.authenticate_publickey(user, key).await;
    accepted(handle, answer.map_err(|_| lost())?).await
}

/// CPV-FR-PZKW: the key that the host accepted before, and then each one.
async fn with_own_keys(
    handle: &mut Handle<ClientHandler>,
    target: &SshTarget,
    offered: &mut Offered,
) -> Result<bool, ComputeError> {
    let place = (target.user.clone(), target.host.clone(), target.port);
    let known = accepted_keys().get(&place).filter(|key| !offered.keys.contains(*key)).cloned();
    for only in known.map(Some).into_iter().chain([None]) {
        offered.only = only;
        let signed_in = match &target.sign_in {
            SignIn::Automatic(all) => with_each_key(handle, target, all, offered).await,
            _ => with_agent(handle, &target.user, offered).await,
        };
        offered.only = None;
        if signed_in? {
            if let Some(key) = &offered.last {
                accepted_keys().insert(place, key.clone());
            }
            return Ok(true);
        }
    }
    Ok(false)
}

/// CPV-FR-WQZD: the own file, then the agent, then the usual files. A source that
/// is not there is no failure.
async fn with_each_key(
    handle: &mut Handle<ClientHandler>,
    target: &SshTarget,
    all: &Automatic,
    offered: &mut Offered,
) -> Result<bool, ComputeError> {
    if let Some(file) = &all.own_file {
        if with_file(handle, target, file, all, offered).await? {
            return Ok(true);
        }
    }
    if all.uses_agent {
        match with_agent(handle, &target.user, offered).await {
            Err(error) if error.code == ERR_SSH_AGENT => {}
            Ok(false) => {}
            done => return done,
        }
    }
    for file in &all.files {
        if with_file(handle, target, file, all, offered).await? {
            return Ok(true);
        }
    }
    Ok(false)
}

async fn with_file(
    handle: &mut Handle<ClientHandler>,
    target: &SshTarget,
    file: &str,
    all: &Automatic,
    offered: &mut Offered,
) -> Result<bool, ComputeError> {
    let passphrase = all.passphrase.as_ref().map(SecretString::expose);
    let key = match keys::try_file(file, passphrase) {
        FileKey::Ready(key) => key,
        FileKey::Locked => {
            if offered.only.is_none() {
                offered.locked.get_or_insert_with(|| file.to_string());
            }
            return Ok(false);
        }
        FileKey::Absent => return Ok(false),
    };
    if !offered.note(key.public_key()) {
        return Ok(false);
    }
    note_cut(with_key(handle, &target.user, *key).await, offered)
}

fn note_cut(
    answer: Result<bool, ComputeError>,
    offered: &mut Offered,
) -> Result<bool, ComputeError> {
    offered.cut = answer.as_ref().is_err_and(|error| error.code == ERR_SSH_UNREACHABLE);
    answer
}

/// RNC-FR-SSHA: offer each key of the SSH agent.
async fn with_agent(
    handle: &mut Handle<ClientHandler>,
    user: &str,
    offered: &mut Offered,
) -> Result<bool, ComputeError> {
    let none = || {
        ComputeError::new(
            ERR_SSH_AGENT,
            "The SSH agent of this computer does not answer. Start it, or choose a key.",
        )
    };
    #[cfg(unix)]
    let agent = russh::keys::agent::client::AgentClient::connect_env().await;
    #[cfg(windows)]
    let agent =
        russh::keys::agent::client::AgentClient::connect_named_pipe(r"\\.\pipe\openssh-ssh-agent")
            .await;
    let mut agent = agent.map_err(|_| none())?;
    let hash = handle.best_supported_rsa_hash().await.ok().flatten().flatten();
    for identity in agent.request_identities().await.map_err(|_| none())? {
        let key = identity.public_key().into_owned();
        if !offered.note(&key) {
            continue;
        }
        // A key that the agent does not sign with is one that the host refused.
        let Ok(tried) = handle.authenticate_publickey_with(user, key, hash, &mut agent).await
        else {
            continue;
        };
        match note_cut(accepted(handle, tried).await, offered) {
            Ok(false) => {}
            done => return done,
        }
    }
    Ok(false)
}

/// Whether the host accepted the key. The SSH library gives a refusal that names
/// no other way to sign in also where the connection ended in the sign-in. That
/// one says nothing of the key (RNC-FR-FAIL).
async fn accepted(
    handle: &Handle<ClientHandler>,
    tried: client::AuthResult,
) -> Result<bool, ComputeError> {
    match tried {
        client::AuthResult::Success => Ok(true),
        client::AuthResult::Failure { remaining_methods, .. } if !remaining_methods.is_empty() => {
            Ok(false)
        }
        client::AuthResult::Failure { .. } => {
            // The task of the connection drops its two ends one after the other.
            let ends = tokio::time::Instant::now() + Duration::from_millis(500);
            while !handle.is_closed() && tokio::time::Instant::now() < ends {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            match handle.is_closed() {
                true => Err(ComputeError::new(
                    ERR_SSH_UNREACHABLE,
                    "The SSH connection ended in the sign-in. Where this happens each time, the SSH server can allow too few keys for one connection (`MaxAuthTries`). With an SSH agent, choose a key file instead.",
                )),
                false => Ok(false),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // CPV-FR-CLDC: only an `https` address with no credential is an approval.
    #[test]
    fn a_banner_gives_the_address_of_an_approval() {
        for (banner, address) in [
            (
                "# Tailscale SSH requires an additional check.\n# To authenticate, visit: https://login.tailscale.com/a/1f2\n",
                Some("https://login.tailscale.com/a/1f2"),
            ),
            ("visit http://login.example.com/a", None),
            ("visit https://me:secret@example.com/a", None),
            ("visit https://", None),
            ("Welcome", None),
        ] {
            assert_eq!(approval_address(banner).as_deref(), address, "{banner}");
        }
    }

    // CPV-FR-CLDC, CPV-FR-SBLD: an approval waits for an author who looks, for 5
    // minutes, and for nobody else. A host that refuses in words ends the
    // connection, and that is no fault of the network. Times are in seconds.
    #[tokio::test(start_paused = true)]
    async fn an_approval_waits_for_an_author_who_looks() {
        const ASKS: &str = "# Tailscale SSH requires an additional check.\n# To authenticate, visit: https://login.example.com/a/1f2";
        const REFUSES: &str = "tailscale: tailnet policy does not permit you";
        const NOTICE: &str = "Authorized users only";
        let unreachable = Some(ERR_SSH_UNREACHABLE);
        for (name, said, answers, accepts, looks, expected) in [
            ("at once", ASKS, 1, Some(true), false, Ok(true)),
            ("approved", ASKS, 290, Some(true), true, Ok(true)),
            ("no approval", ASKS, 400, Some(true), true, Err(Some(ERR_SSH_APPROVAL))),
            ("nobody looks", ASKS, 290, Some(true), false, Err(Some(ERR_SSH_APPROVAL))),
            ("a lost network", ASKS, 9, None, true, Err(unreachable)),
            ("refused in words", REFUSES, 1, None, true, Ok(false)),
            ("a notice, and a lost network", NOTICE, 1, None, true, Err(unreachable)),
            ("a silent host", "", 400, Some(true), true, Err(unreachable)),
        ] {
            let banner = Banner::default();
            let answer = async {
                if !said.is_empty() {
                    banner.heard(said);
                }
                tokio::time::sleep(Duration::from_secs(answers)).await;
                accepts.ok_or_else(lost)
            };
            let heard = Mutex::new(Vec::new());
            let asks = |address: Option<&str>| {
                heard.lock().unwrap().push(address.map(str::to_string));
            };
            let asks: Option<Asks<'_>> = if looks { Some(&asks) } else { None };
            let answer = with_approval(answer, "box", &banner, asks).await;
            assert_eq!(answer.map_err(|error| Some(error.code)), expected, "{name}");
            let address = Some("https://login.example.com/a/1f2".to_string());
            let told = if looks && said == ASKS { vec![address, None] } else { Vec::new() };
            assert_eq!(*heard.lock().unwrap(), told, "{name}");
        }
    }
}
