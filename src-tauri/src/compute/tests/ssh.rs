//! The one SSH path against an SSH server on this computer.

use std::sync::Arc;

use super::ssh_server;
use crate::agentic::SecretString;
use crate::compute::keys;
use crate::compute::shell::{capture, Input, RemoteShell};
use crate::compute::ssh::{connect, Automatic, SignIn, SshTarget};
use crate::compute::{
    ERR_HOST_KEY_MISMATCH, ERR_HOST_KEY_UNCONFIRMED, ERR_PROVIDER_INVALID, ERR_SSH_AUTH,
    ERR_SSH_KEY_LOCKED, ERR_SSH_UNREACHABLE,
};

fn target(port: u16, key: &str, fingerprint: Option<String>) -> SshTarget {
    SshTarget {
        host: "127.0.0.1".to_string(),
        port,
        user: "agent".to_string(),
        sign_in: SignIn::Key {
            private: Arc::new(SecretString::new(key.to_string())),
            passphrase: None,
        },
        jump: None,
        proxy_command: None,
        fingerprint,
    }
}

// CPV-FR-HKEY, CPV-FR-MISM, CPV-FR-TSSH, CPV-FR-ERRS: no authentication happens
// with an unconfirmed or a different host key, and the first one reports the
// fingerprint to confirm.
#[tokio::test]
async fn no_login_happens_before_the_host_key_matches() {
    let client = keys::generate("client").unwrap();
    let server = ssh_server::start(&client.public).await;
    let key = client.private.expose();

    let (error, seen) = connect(&target(server.port, key, None)).await.err().unwrap();
    assert_eq!(error.code, ERR_HOST_KEY_UNCONFIRMED);
    assert_eq!(seen.map(|key| key.fingerprint), Some(server.fingerprint.clone()));
    let other = Some("SHA256:other".to_string());
    let (error, _) = connect(&target(server.port, key, other)).await.err().unwrap();
    assert_eq!(error.code, ERR_HOST_KEY_MISMATCH);
    assert!(server.logins.lock().unwrap().is_empty());

    let stranger = keys::generate("stranger").unwrap();
    let pinned = Some(server.fingerprint.clone());
    let refused = connect(&target(server.port, stranger.private.expose(), pinned)).await;
    assert_eq!(refused.err().unwrap().0.code, ERR_SSH_AUTH);
}

// CPV-FR-ONEP, REX-FR-SERV: a script gets its input and gives its two streams
// and its status, and a reverse tunnel reaches a port of this computer.
#[tokio::test]
async fn a_script_runs_and_a_reverse_tunnel_reaches_this_computer() {
    let client = keys::generate("client").unwrap();
    let server = ssh_server::start(&client.public).await;
    let pinned = Some(server.fingerprint.clone());
    let shell = connect(&target(server.port, client.private.expose(), pinned)).await.ok().unwrap();

    // The login shell gets no quote, new line, backslash, or `!` of the script.
    let script = "printf '%s|' \"it's\" 'a\\b' '!x'\nexit 0";
    let quoted = capture(&shell, script, Input::None).await.unwrap();
    assert_eq!(quoted.stdout, b"it's|a\\b|!x|");
    let command = server.commands.lock().unwrap().last().cloned().unwrap();
    let words = command.strip_prefix("exec sh -c '").and_then(|c| c.strip_suffix('\''));
    assert!(!words.expect("a `sh` command").contains(['\'', '\\', '!', '\n']), "{command}");

    let input = Input::Bytes(b"one\ntwo\n".to_vec());
    let answer = capture(&shell, "cat; echo problem >&2; exit 3", input).await.unwrap();
    assert_eq!((answer.status, answer.stdout.as_slice()), (3, &b"one\ntwo\n"[..]));
    assert_eq!(answer.stderr, b"problem\n");

    let local = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let local_port = local.local_addr().unwrap().port();
    let served = tokio::spawn(async move {
        use tokio::io::AsyncWriteExt;
        let (mut socket, _) = local.accept().await.unwrap();
        socket.write_all(b"served").await.unwrap();
    });
    let tunnel = shell.reverse_tunnel(local_port, None).await.unwrap();
    let mut text = String::new();
    let mut far = tokio::net::TcpStream::connect(("127.0.0.1", tunnel.remote_port)).await.unwrap();
    tokio::io::AsyncReadExt::read_to_string(&mut far, &mut text).await.unwrap();
    assert_eq!(text, "served");
    served.await.unwrap();
}

// RNC-FR-RETR, RNC-FR-FAIL: a connection that breaks says nothing of the key, and
// a transfer ends with its connection. The other side of each one is a refusal
// that is final, or a wait with no end.
#[tokio::test]
async fn a_connection_that_breaks_is_one_to_try_again() {
    use ssh_server::Break;
    let client = keys::generate("client").unwrap();
    let server = ssh_server::start(&client.public).await;
    let wanted = target(server.port, client.private.expose(), Some(server.fingerprint.clone()));

    *server.breaks.lock().unwrap() = Some(Break::InTheSignIn);
    assert_eq!(connect(&wanted).await.err().unwrap().0.code, ERR_SSH_UNREACHABLE);

    *server.breaks.lock().unwrap() = Some(Break::InACommand);
    let shell = connect(&wanted).await.ok().unwrap();
    let endless = Input::Reader(Box::pin(tokio::io::repeat(0)));
    assert_eq!(capture(&shell, "cat", endless).await.err().unwrap().code, ERR_SSH_UNREACHABLE);
}

// RNC-FR-SSHA, RNC-FR-SSHX: a connection goes through the jump host, which must
// have its confirmed key too, and a joined program gets and gives bytes.
#[tokio::test]
async fn a_program_is_joined_through_a_jump_host() {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    let client = keys::generate("client").unwrap();
    let server = ssh_server::start(&client.public).await;
    let jump = ssh_server::start(&client.public).await;
    let key = client.private.expose();
    let mut wanted = target(server.port, key, Some(server.fingerprint.clone()));

    wanted.jump = Some(Arc::new(target(jump.port, key, None)));
    let (error, seen) = connect(&wanted).await.err().unwrap();
    assert_eq!((error.code, seen), (ERR_HOST_KEY_UNCONFIRMED, None));
    assert!(error.message.contains("jump host"), "{error:?}");
    assert!(server.logins.lock().unwrap().is_empty());

    wanted.jump = Some(Arc::new(target(jump.port, key, Some(jump.fingerprint.clone()))));
    let shell = connect(&wanted).await.unwrap();
    let mut stream = shell.join("read line; echo \"got $line\"").await.unwrap();
    stream.write_all(b"hello\n").await.unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await.unwrap();
    assert_eq!(answer, "got hello\n");
    assert_eq!(jump.logins.lock().unwrap().len(), 1);
}

// CPV-FR-MVJK, TSC-FR-OKNR: a host of the tailnet gets no key, and its host key
// must be confirmed first.
#[tokio::test]
async fn a_host_of_the_tailnet_knows_the_author() {
    use ssh_server::Tailnet;
    let client = keys::generate("client").unwrap();
    let server = ssh_server::start(&client.public).await;
    let mut wanted = target(server.port, "", None);
    wanted.sign_in = SignIn::Tailscale;
    let is = |tailnet| *server.tailnet.lock().unwrap() = tailnet;

    is(Some(Tailnet::Accepts));
    assert_eq!(connect(&wanted).await.err().unwrap().0.code, ERR_HOST_KEY_UNCONFIRMED);
    wanted.fingerprint = Some(server.fingerprint.clone());
    let shell = connect(&wanted).await.ok().unwrap();
    assert_eq!(capture(&shell, "echo hi", Input::None).await.unwrap().stdout, b"hi\n");

    is(Some(Tailnet::Refuses("tailnet policy does not permit you")));
    let (error, _) = connect(&wanted).await.err().unwrap();
    assert_eq!(error.code, ERR_SSH_AUTH);
    assert!(error.message.ends_with("The host says: tailnet policy does not permit you"));
    is(None);
    assert_eq!(connect(&wanted).await.err().unwrap().0.code, ERR_SSH_AUTH);
    assert!(server.logins.lock().unwrap().is_empty(), "no key was offered");
}

// CPV-FR-JXME, CPV-FR-KZJA: the streams of the command carry the connection, its
// end ends each process of the command, and its error output says why it failed.
#[cfg(unix)]
#[tokio::test]
async fn a_proxy_command_carries_the_connection() {
    use crate::child_group::tests::lingering::{gone, pid_in, KillOnDrop};
    let client = keys::generate("client").unwrap();
    let server = ssh_server::start(&client.public).await;
    let folder = tempfile::tempdir().unwrap();
    let pid_file = folder.path().join("pid");
    let _guard = KillOnDrop(pid_file.clone());
    let mut wanted = target(server.port, client.private.expose(), Some(server.fingerprint.clone()));
    // Only the command knows the port.
    let port = std::mem::replace(&mut wanted.port, 1);
    let relay = format!("exec 3<>/dev/tcp/%h/{port}; cat <&3 & exec cat >&3");
    wanted.proxy_command = Some(format!(
        "sleep 600 2>/dev/null >&2 & echo $! > '{}'; exec bash -c '{relay}'",
        pid_file.display()
    ));
    let shell = connect(&wanted).await.ok().unwrap();
    assert_eq!(capture(&shell, "echo hi", Input::None).await.unwrap().stdout, b"hi\n");
    let started = pid_in(&pid_file);
    drop(shell);
    assert!(gone(started), "the process that the command started is stopped");

    wanted.proxy_command = Some("echo first >&2; echo 'no session for %r' >&2; exit 1".to_string());
    let (error, _) = connect(&wanted).await.err().unwrap();
    assert_eq!(error.code, ERR_SSH_UNREACHABLE);
    assert!(error.message.ends_with("It says: no session for agent"), "{}", error.message);

    wanted.host = "box;id".to_string();
    assert_eq!(connect(&wanted).await.err().unwrap().0.code, ERR_PROVIDER_INVALID);
}

/// The text of a new key that needs `passphrase`.
fn locked_key(passphrase: &str) -> String {
    use russh::keys::ssh_key::{Cipher, Kdf, LineEnding};
    let key = keys::decode(keys::generate("locked").unwrap().private.expose(), None).unwrap();
    let kdf = Kdf::Bcrypt { salt: vec![7; 16], rounds: 1 };
    let locked = key.encrypt_with(Cipher::Aes256Ctr, kdf, 7, passphrase).unwrap();
    locked.to_openssh(LineEnding::LF).unwrap().to_string()
}

// CPV-FR-WQZD, CPV-FR-HVXK, CPV-FR-PZKW: each key that the computer has gets its turn, also
// where the host takes few keys for one connection, and a locked key file is
// named only where no other key opens the host.
#[tokio::test]
async fn an_automatic_sign_in_offers_each_key_one_time() {
    let folder = tempfile::tempdir().unwrap();
    let client = keys::generate("client").unwrap();
    let server = ssh_server::start(&client.public).await;
    *server.most_keys.lock().unwrap() = Some(2);
    let write = |name: &str, text: &str| {
        let path = folder.path().join(name);
        std::fs::write(&path, text).unwrap();
        path.to_string_lossy().into_owned()
    };
    let strangers: Vec<String> = (0..5)
        .map(|n| write(&format!("stranger{n}"), keys::generate("x").unwrap().private.expose()))
        .collect();
    let own = write("own", client.private.expose());
    let locked = write("locked", &locked_key("passphrase"));
    let absent = folder.path().join("absent").to_string_lossy().into_owned();
    let mut wanted = target(server.port, "", Some(server.fingerprint.clone()));
    let mut with = |own_file: &str, files: &[&String]| {
        wanted.sign_in = SignIn::Automatic(Arc::new(Automatic {
            own_file: Some(own_file.to_string()),
            uses_agent: false,
            files: files.iter().map(|file| file.to_string()).collect(),
            passphrase: None,
        }));
        server.logins.lock().unwrap().clear();
        wanted.clone()
    };
    let offered = || server.logins.lock().unwrap().len();

    let [a, b, c, d, e] = &strangers[..] else { panic!("five keys") };
    // One key for each connection, and at most five connections.
    *server.most_keys.lock().unwrap() = Some(1);
    let refused = connect(&with(a, &[b, c, d, e, &own])).await.err().unwrap();
    assert_eq!((refused.0.code, offered()), (ERR_SSH_UNREACHABLE, 5));
    *server.most_keys.lock().unwrap() = Some(2);

    // `a` is there two times, and the host gets it one time.
    let many = with(a, &[a, b, &locked, c, d, e, &own]);
    assert!(connect(&many).await.is_ok());
    assert_eq!(offered(), 6);
    // CPV-FR-PZKW: the next connection offers only the key that the host accepted.
    assert!(connect(&with(a, &[a, b, &locked, c, d, e, &own])).await.is_ok());
    assert_eq!(offered(), 1);

    assert!(connect(&with(&absent, &[&own])).await.is_ok(), "a file that is not there");
    let (error, _) = connect(&with(&locked, &[a])).await.err().unwrap();
    assert_eq!(error.code, ERR_SSH_KEY_LOCKED);
    assert!(error.message.contains(&locked), "{error}");
    let (error, _) = connect(&with(a, &[])).await.err().unwrap();
    assert_eq!(error.code, ERR_SSH_AUTH);
    let (error, _) = connect(&with(&absent, &[])).await.err().unwrap();
    assert!(error.code == ERR_SSH_AUTH && error.message.contains("no SSH key"), "{error}");
}
