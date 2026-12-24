//! The hosts of the SSH configuration file of the author (RNC-FR-SSHA).
//!
//! The file is read for the names, the users, the ports, the key files, and the
//! jump hosts that it gives. No other option is used, and nothing in it is run.

use serde::Serialize;

/// One `Host` that names a computer.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigHost {
    pub alias: String,
    pub host: String,
    pub user: String,
    pub port: u16,
    pub key_path: String,
    /// The alias or the address of the jump host.
    pub jump: String,
}

/// Whether a name fits a pattern with `*` and `?`.
fn fits(pattern: &str, name: &str) -> bool {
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
    Some((word.to_lowercase(), value.trim_matches('"').to_string()))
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
        let value = |wanted: &str| {
            blocks
                .iter()
                .filter(|(names, _)| applies(names))
                .flat_map(|(_, options)| options)
                .find(|(word, _)| word == wanted)
                .map(|(_, value)| value.clone())
        };
        let host = value("hostname").unwrap_or_else(|| alias.clone()).replace("%h", alias);
        let jump = value("proxyjump").filter(|jump| jump != "none").unwrap_or_default();
        found.push(ConfigHost {
            alias: alias.clone(),
            host,
            user: value("user").unwrap_or_default(),
            port: value("port").and_then(|port| port.parse().ok()).unwrap_or(22),
            key_path: value("identityfile").unwrap_or_default(),
            // Of a chain, the last one is next to the host.
            jump: jump.rsplit(',').next().unwrap_or_default().trim().to_string(),
        });
    }
    found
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
        };
        assert_eq!(
            hosts(text),
            [
                host("box", "box.example.com", 2222, "~/.ssh/work key", ""),
                host("lab", "lab", 2200, "", "box"),
                host("old.example.org", "old.example.org", 2200, "", ""),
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
