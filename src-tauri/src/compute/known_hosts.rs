//! The hosts whose keys the author accepted before, with another SSH program
//! (CPV-FR-GLRT, CPV-FR-DKZE).

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use ring::hmac;
use russh::keys::PublicKey;

use super::keys::{self, HostKey};
use super::ssh_config::fits;

/// No such file of an author is larger.
const MOST_BYTES: u64 = 16 * 1024 * 1024;

/// What the file says of one key of one host.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Unknown,
    Known,
    /// The host has another key of this type there.
    Differs,
    Revoked,
}

/// The text of `~/.ssh/known_hosts` of this computer.
pub fn text() -> String {
    crate::fs::read_user_text("~/.ssh/known_hosts", MOST_BYTES).unwrap_or_default()
}

/// One line of the file that is of a host.
struct Entry<'a> {
    /// Such as `revoked`, and empty for most lines.
    mark: &'a str,
    algorithm: &'a str,
    fingerprint: Option<String>,
}

fn entries<'a>(text: &'a str, host: &str, port: u16) -> Vec<Entry<'a>> {
    let name = match port {
        22 => host.to_lowercase(),
        _ => format!("[{}]:{port}", host.to_lowercase()),
    };
    let mut found = Vec::new();
    for line in text.lines().map(str::trim).filter(|line| !line.starts_with('#')) {
        let (mark, line) = match line.strip_prefix('@') {
            Some(marked) => marked.split_once(char::is_whitespace).unwrap_or((marked, "")),
            None => ("", line),
        };
        let mut words = line.split_whitespace();
        let (Some(names), Some(algorithm), Some(encoded)) =
            (words.next(), words.next(), words.next())
        else {
            continue;
        };
        if names_host(names, &name) {
            let key = PublicKey::from_openssh(&format!("{algorithm} {encoded}")).ok();
            found.push(Entry { mark, algorithm, fingerprint: key.as_ref().map(keys::fingerprint) });
        }
    }
    found
}

/// Whether the author revoked this key of the host.
pub fn is_revoked(text: &str, host: &str, port: u16, fingerprint: &str) -> bool {
    entries(text, host, port)
        .iter()
        .any(|entry| entry.mark == "revoked" && entry.fingerprint.as_deref() == Some(fingerprint))
}

pub fn verdict(text: &str, host: &str, port: u16, key: &HostKey) -> Verdict {
    if is_revoked(text, host, port, &key.fingerprint) {
        return Verdict::Revoked;
    }
    let mut found = Verdict::Unknown;
    for entry in entries(text, host, port).iter().filter(|e| e.algorithm == key.algorithm) {
        match (entry.mark, entry.fingerprint.as_ref() == Some(&key.fingerprint)) {
            ("", true) => found = Verdict::Known,
            ("", false) if found == Verdict::Unknown => found = Verdict::Differs,
            _ => {}
        }
    }
    found
}

/// Whether the first field of a line is of this host.
fn names_host(names: &str, name: &str) -> bool {
    if let Some(hashed) = names.strip_prefix("|1|") {
        return is_hash_of(hashed, name).unwrap_or(false);
    }
    let mut is_named = false;
    for pattern in names.split(',').map(str::to_lowercase) {
        match pattern.strip_prefix('!') {
            Some(refused) if fits(refused, name) => return false,
            None if fits(&pattern, name) => is_named = true,
            _ => {}
        }
    }
    is_named
}

fn is_hash_of(hashed: &str, name: &str) -> Option<bool> {
    let (salt, hash) = hashed.split_once('|')?;
    let (salt, hash) = (STANDARD.decode(salt).ok()?, STANDARD.decode(hash).ok()?);
    let salt = hmac::Key::new(hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, &salt);
    Some(hmac::verify(&salt, name.as_bytes(), &hash).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    // CPV-FR-GLRT, CPV-FR-DKZE.
    #[test]
    fn the_file_says_what_the_author_knows_of_a_key() {
        let key = |name: &str| keys::generate(name).unwrap().public;
        let (own, other) = (key("own"), key("other"));
        let bare = |line: &str| line.rsplit_once(' ').unwrap().0.to_string();
        let (own, other) = (bare(&own), bare(&other));
        let seen = keys::host_key(&PublicKey::from_openssh(&own).unwrap());
        let hashed = |name: &str| {
            let salt = [7u8; 20];
            let tag = hmac::sign(
                &hmac::Key::new(hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, &salt),
                name.as_bytes(),
            );
            format!("|1|{}|{}", STANDARD.encode(salt), STANDARD.encode(tag.as_ref()))
        };
        use Verdict::{Differs, Known, Revoked, Unknown};
        for (name, text, port, expected) in [
            ("no file", String::new(), 22, Unknown),
            ("same key", format!("box.example.com {own}"), 22, Known),
            ("one of the names", format!("a,BOX.example.com,192.0.2.1 {own} me@x"), 22, Known),
            ("a pattern", format!("*.example.com {own}"), 22, Known),
            ("a refused pattern", format!("*.example.com,!box.* {own}"), 22, Unknown),
            ("hashed", format!("{} {own}", hashed("box.example.com")), 22, Known),
            ("hashed, another host", format!("{} {own}", hashed("lab")), 22, Unknown),
            ("port", format!("[box.example.com]:2222 {own}"), 2222, Known),
            ("another port", format!("box.example.com {own}"), 2222, Unknown),
            ("another key", format!("box.example.com {other}"), 22, Differs),
            (
                "a new key next to the old one",
                format!("box.example.com {other}\nbox.example.com {own}"),
                22,
                Known,
            ),
            ("another type", "box.example.com ssh-rsa AAAAB3NzaC1yc2E=".to_string(), 22, Unknown),
            ("revoked", format!("box.example.com {own}\n@revoked * {own}\n"), 22, Revoked),
            ("an authority", format!("@cert-authority *.example.com {own}"), 22, Unknown),
            ("a comment", format!("# box.example.com {own}"), 22, Unknown),
            ("damaged", "|1|x|y ssh-ed25519\nbox.example.com ssh-ed25519 !!".into(), 22, Differs),
        ] {
            assert_eq!(verdict(&text, "box.example.com", port, &seen), expected, "{name}");
        }
    }
}
