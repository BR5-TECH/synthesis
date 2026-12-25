//! The hosts of the SSH configuration file of the author (RNC-FR-SSHA).
//!
//! The file is read for the names, the users, the ports, the key files, the
//! jump hosts, and the proxy commands that it gives. No other option is used, and
//! nothing in it is run here: the author sees a proxy command in the form first.

use serde::Serialize;

const MOST_BYTES: u64 = 1024 * 1024;

/// One `Host` that names a computer.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigHost {
    pub alias: String,
    pub host: String,
    pub user: String,
    pub port: u16,
    pub key_path: String,
    /// The aliases or the addresses of the jump hosts, with a comma between them.
    pub jump: String,
    pub proxy_command: String,
}

/// Whether a name fits a pattern with `*` and `?`.
pub(super) fn fits(pattern: &str, name: &str) -> bool {
    let (mut pattern, mut name) = (pattern.chars(), name.chars());
    match (pattern.next(), name.clone().next()) {
        (None, None) => true,
        (Some('*'), _) => {
            let rest = pattern.as_str();
            loop {
                if fits(rest, name.as_str()) {
                    return true;
                }
                if name.next().is_none() {
                    return false;
                }
            }
        }
        (Some(a), Some(b)) if a == b || a == '?' => {
            name.next();
            fits(pattern.as_str(), name.as_str())
        }
        _ => false,
    }
}

/// The key word and the value of a line.
fn option(line: &str) -> Option<(String, String)> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let (word, value) = line.split_once(|c: char| c.is_whitespace() || c == '=')?;
    let value = value.trim_start_matches(|c: char| c.is_whitespace() || c == '=').trim();
    let word = word.to_lowercase();
    // `ssh` gives a proxy command to the shell as it is written, with its quotes.
    let value = if word == "proxycommand" { value } else { value.trim_matches('"') };
    Some((word, value.to_string()))
}

/// The key words and the values of one block.
type Options = Vec<(String, String)>;

/// The hosts of a configuration text. The first value of an option counts, as in
/// `ssh`. A pattern names no computer, and its options apply to the hosts that
/// fit it.
pub fn hosts(text: &str) -> Vec<ConfigHost> {
    let mut blocks: Vec<(Vec<String>, Options)> = vec![(vec!["*".to_string()], Vec::new())];
    for (word, value) in text.lines().filter_map(option) {
        match word.as_str() {
            "host" => {
                blocks.push((value.split_whitespace().map(str::to_string).collect(), Vec::new()))
            }
            // A condition of `Match` can run a program, so its block fits nobody.
            "match" => blocks.push((Vec::new(), Vec::new())),
            _ => {
                if let Some((_, options)) = blocks.last_mut() {
                    options.push((word, value));
                }
            }
        }
    }
    let is_name = |name: &&String| !name.contains(['*', '?', '!']);
    let mut found: Vec<ConfigHost> = Vec::new();
    for alias in blocks.iter().flat_map(|(names, _)| names).filter(is_name) {
        if found.iter().any(|host| &host.alias == alias) {
            continue;
        }
        let applies = |names: &[String]| {
            let refused = names.iter().filter_map(|n| n.strip_prefix('!')).any(|n| fits(n, alias));
            !refused && names.iter().any(|name| fits(name, alias))
        };
        let first = |wanted: &[&str]| {
            blocks
                .iter()
                .filter(|(names, _)| applies(names))
                .flat_map(|(_, options)| options)
                .find(|(word, _)| wanted.contains(&word.as_str()))
                .cloned()
        };
        let value = |wanted: &str| first(&[wanted]).map(|(_, value)| value);
        let host = value("hostname").unwrap_or_else(|| alias.clone()).replace("%h", alias);
        // The first of the two counts, and `none` ends the search too.
        let (way, through) = first(&["proxyjump", "proxycommand"])
            .filter(|(_, through)| through != "none")
            .unwrap_or_default();
        let (jump, proxy_command) = match way.as_str() {
            "proxycommand" => (String::new(), through),
            _ => (through, String::new()),
        };
        found.push(ConfigHost {
            alias: alias.clone(),
            host,
            user: value("user").unwrap_or_default(),
            port: value("port").and_then(|port| port.parse().ok()).unwrap_or(22),
            key_path: value("identityfile").unwrap_or_default(),
            jump,
            proxy_command,
        });
    }
    found
}

/// The hosts of the configuration file of this computer.
pub fn read() -> Vec<ConfigHost> {
    let text = crate::fs::read_user_text("~/.ssh/config", MOST_BYTES);
    text.map(|text| hosts(&text)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    // RNC-FR-SSHA.
    #[test]
    fn a_configuration_gives_its_computers() {
        let text = "
# Work
User everybody
Host box build-?
  HostName box.example.com
  Port 2222
  IdentityFile \"~/.ssh/work key\"
Host = lab
  ProxyJump first,box
Host *.example.org !old.example.org
  User guest
Match exec \"rm -rf /\"
  User nobody
Host old.example.org
  ProxyJump none
  ProxyCommand never
Host ssm
  ProxyCommand sh -c \"aws ssm start-session --target %h --parameters 'portNumber=%p'\"
  ProxyJump box
Host *
  Port 2200
";
        let host = |alias: &str, host: &str, port, key: &str, jump: &str| ConfigHost {
            alias: alias.to_string(),
            host: host.to_string(),
            user: "everybody".to_string(),
            port,
            key_path: key.to_string(),
            jump: jump.to_string(),
            proxy_command: String::new(),
        };
        let command =
            "sh -c \"aws ssm start-session --target %h --parameters 'portNumber=%p'\"".to_string();
        assert_eq!(
            hosts(text),
            [
                host("box", "box.example.com", 2222, "~/.ssh/work key", ""),
                host("lab", "lab", 2200, "", "first,box"),
                host("old.example.org", "old.example.org", 2200, "", ""),
                ConfigHost { proxy_command: command, ..host("ssm", "ssm", 2200, "", "") },
            ]
        );
        for (pattern, name, expected) in [
            ("build-?", "build-7", true),
            ("build-?", "build-", false),
            ("*.org", "a.b.org", true),
            ("*", "", true),
            ("a*c", "abd", false),
        ] {
            assert_eq!(fits(pattern, name), expected, "{pattern} {name}");
        }
    }
}
