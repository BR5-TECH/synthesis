//! The Tailscale that the author installed on this computer
//! (`specifications/core/TSC-tailscale.md`). The application reads its state and
//! changes nothing in it (TSC-FR-UURQ).

use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Runtime};

use crate::host_program::{run_bounded, RunError};
use crate::log_fields;
use crate::logging::{self, Domain, BUFFER};

/// TSC-FR-QLIL.
const READ_LIMIT: Duration = Duration::from_secs(3);
const FRESH: Duration = Duration::from_secs(10);
/// A tailnet can hold thousands of computers, and the list is for a choice.
const MOST_COMPUTERS: usize = 500;

/// TSC-FR-IUPB.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    NotInstalled,
    Stopped,
    NeedsSignIn,
    Running,
    #[default]
    Unknown,
}

/// TSC-FR-TJLA: another computer of the tailnet.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Computer {
    pub name: String,
    pub address: String,
    pub os: String,
    pub online: bool,
    pub tailscale_ssh: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tailnet {
    pub state: State,
    /// TSC-FR-XPVI: the IPv4 address first. Empty where Tailscale does not run.
    pub addresses: Vec<IpAddr>,
    pub name: String,
    /// The end of each name of this tailnet.
    pub suffix: String,
    pub computers: Vec<Computer>,
}

/// The contract of `list_tailscale_computers`.
#[derive(Clone, Debug, Serialize)]
pub struct Listed {
    pub state: State,
    pub computers: Vec<Computer>,
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

/// A name in the tailnet. The vendor ends it with a dot.
fn dns_name(node: &Value) -> &str {
    text(&node["DNSName"]).trim_end_matches('.')
}

fn addresses(node: &Value) -> Vec<IpAddr> {
    let entries = node["TailscaleIPs"].as_array().into_iter().flatten();
    let mut found: Vec<IpAddr> = entries.filter_map(|ip| text(ip).parse().ok()).collect();
    found.sort_by_key(IpAddr::is_ipv6);
    found
}

/// What the author can connect to. Phones, nodes that another tailnet shares
/// this one with, and the exit nodes of a VPN vendor are no such computers.
fn computer(node: &Value, resolves: bool) -> Option<Computer> {
    let is_true = |name: &str| node[name].as_bool() == Some(true);
    let full = dns_name(node);
    let os = text(&node["OS"]);
    let is_host = !is_true("Expired")
        && !is_true("ShareeNode")
        && !full.ends_with(".mullvad.ts.net")
        && !matches!(os, "iOS" | "android" | "tvOS");
    let ip = addresses(node).first().map(IpAddr::to_string);
    let address = if resolves && !full.is_empty() { Some(full.to_string()) } else { ip };
    let name = match full.split('.').next() {
        Some(first) if !first.is_empty() => first,
        _ => text(&node["HostName"]),
    };
    Some(Computer {
        address: address.filter(|_| is_host)?,
        name: name.to_string(),
        os: os.to_string(),
        online: is_true("Online"),
        tailscale_ssh: node["sshHostKeys"].as_array().is_some_and(|keys| !keys.is_empty()),
    })
}

/// TSC-FR-IUPB: read the answer of `tailscale status --json`.
fn read(answer: &str) -> Tailnet {
    let Ok(status) = serde_json::from_str::<Value>(answer) else { return Tailnet::default() };
    let state = match text(&status["BackendState"]) {
        "Running" => State::Running,
        "Stopped" => State::Stopped,
        "NeedsLogin" | "NeedsMachineAuth" => State::NeedsSignIn,
        _ => State::Unknown,
    };
    let net = &status["CurrentTailnet"];
    let suffix = [&net["MagicDNSSuffix"], &status["MagicDNSSuffix"]]
        .into_iter()
        .map(|suffix| text(suffix).trim_matches('.'))
        .find(|suffix| !suffix.is_empty())
        .unwrap_or_default()
        .to_string();
    if state != State::Running {
        return Tailnet { state, suffix, ..Default::default() };
    }
    let resolves = net["MagicDNSEnabled"].as_bool() == Some(true);
    let peers = status["Peer"].as_object().into_iter().flat_map(|peers| peers.values());
    let mut computers: Vec<_> = peers.filter_map(|peer| computer(peer, resolves)).collect();
    computers.sort_by(|a, b| (!a.online, &a.name).cmp(&(!b.online, &b.name)));
    computers.truncate(MOST_COMPUTERS);
    let own = &status["Self"];
    let name = dns_name(own).to_string();
    Tailnet { state, addresses: addresses(own), name, suffix, computers }
}

/// TSC-FR-GULX.
fn folders() -> Vec<PathBuf> {
    let path = std::env::var("PATH").ok();
    let mut folders = crate::agentic::detection_directories(path.as_deref(), None);
    for folder in [
        "/Applications/Tailscale.app/Contents/MacOS",
        "/usr/sbin",
        "/snap/bin",
        r"C:\Program Files\Tailscale",
    ] {
        folders.push(PathBuf::from(folder));
    }
    folders
}

fn find_in(folders: &[PathBuf]) -> Option<String> {
    let names = ["tailscale", "Tailscale", "tailscale.exe"];
    crate::agentic::detect_in(folders, &names, &crate::agentic::RealFileProbe)
}

fn ask(program: Option<String>, limit: Duration) -> Tailnet {
    let state = |state| Tailnet { state, ..Default::default() };
    let Some(program) = program else { return state(State::NotInstalled) };
    let mut command = std::process::Command::new(program);
    // The program of the macOS application opens its window without this.
    command.args(["status", "--json"]).env("TAILSCALE_BE_CLI", "1");
    match run_bounded(command, limit) {
        Ok(answer) => read(&answer),
        // The program is there, and what it talks to is not.
        Err(RunError::Status) => state(State::Stopped),
        Err(_) => state(State::Unknown),
    }
}

/// The last answer of a Tailscale that runs, and the last name of the tailnet.
/// The program gives no name while its service is away.
static LAST: Mutex<(Option<(Instant, Tailnet)>, String)> = Mutex::new((None, String::new()));

/// The Tailscale of this computer now. It starts a program, so an async caller
/// uses [`now`].
fn now_blocking(fresh: Duration) -> Tailnet {
    let mut last = LAST.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some((_, tailnet)) = last.0.as_ref().filter(|(at, _)| at.elapsed() < fresh) {
        return tailnet.clone();
    }
    let mut tailnet = ask(find_in(&folders()), READ_LIMIT);
    match tailnet.suffix.is_empty() {
        true => tailnet.suffix.clone_from(&last.1),
        false => last.1.clone_from(&tailnet.suffix),
    }
    // The author corrects each other state and tries again at once.
    let runs = tailnet.state == State::Running;
    last.0 = runs.then(|| (Instant::now(), tailnet.clone()));
    tailnet
}

/// TSC-FR-WYCJ: the Tailscale of the computer where this process runs.
pub async fn now() -> Tailnet {
    tokio::task::spawn_blocking(|| now_blocking(FRESH)).await.unwrap_or_default()
}

/// [`now`] with no earlier answer, for a setup that the author makes.
pub async fn read_again() -> Tailnet {
    tokio::task::spawn_blocking(|| now_blocking(Duration::ZERO)).await.unwrap_or_default()
}

/// Whether an address is one that Tailscale gives.
pub fn is_address_of_a_tailnet(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => ip.octets()[0] == 100 && ip.octets()[1] & 0b1100_0000 == 64,
        IpAddr::V6(ip) => ip.segments()[..3] == [0xfd7a, 0x115c, 0xa1e0],
    }
}

/// TSC-FR-FTCF: why a host of the tailnet does not answer, where Tailscale on
/// this computer is the cause.
fn explain(host: &str, tailnet: &Tailnet) -> Option<&'static str> {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let ends = |suffix: &str| {
        host.strip_suffix(&suffix.to_ascii_lowercase()).is_some_and(|rest| rest.ends_with('.'))
    };
    let there = match host.parse::<IpAddr>() {
        Ok(ip) => is_address_of_a_tailnet(ip),
        Err(_) => ends("ts.net") || (!tailnet.suffix.is_empty() && ends(&tailnet.suffix)),
    };
    match tailnet.state {
        State::Stopped if there => {
            Some("Tailscale is not connected on this computer. Open Tailscale and connect it.")
        }
        State::NeedsSignIn if there => {
            Some("Tailscale on this computer needs a sign-in or an approval. Open Tailscale and complete it.")
        }
        _ => None,
    }
}

/// TSC-FR-FTCF for the first host that Tailscale explains.
pub async fn why_unreachable(hosts: &[&str]) -> Option<&'static str> {
    // An address of another network needs no look at Tailscale.
    let can_be = |host: &&&str| host.parse::<IpAddr>().map_or(true, is_address_of_a_tailnet);
    let hosts: Vec<&&str> = hosts.iter().filter(can_be).collect();
    if hosts.is_empty() {
        return None;
    }
    let tailnet = now().await;
    hosts.into_iter().find_map(|host| explain(host, &tailnet))
}

/// TSC-FR-HQUF: one record for each change of the state.
pub fn note<R: Runtime>(app: &AppHandle<R>, tailnet: &Tailnet) {
    static NOTED: Mutex<Option<State>> = Mutex::new(None);
    let before =
        NOTED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).replace(tailnet.state);
    if before != Some(tailnet.state) {
        logging::log_info(
            app,
            &BUFFER,
            &[Domain::Backend, Domain::Remote],
            "the state of Tailscale was read",
            log_fields! {
                "state" => serde_json::to_value(tailnet.state).unwrap_or_default(),
                "computers" => tailnet.computers.len()
            },
        );
    }
}

/// TSC-FR-TJLA.
#[tauri::command]
pub async fn list_tailscale_computers<R: Runtime>(app: AppHandle<R>) -> Result<Listed, String> {
    let tailnet = now().await;
    note(&app, &tailnet);
    Ok(Listed { state: tailnet.state, computers: tailnet.computers })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn running() -> Value {
        json!({
            "BackendState": "Running",
            "CurrentTailnet": { "MagicDNSSuffix": "tail1.ts.net", "MagicDNSEnabled": true },
            "Self": {
                "DNSName": "laptop.tail1.ts.net.",
                "TailscaleIPs": ["fd7a:115c:a1e0::1", "100.101.1.1"]
            },
            "Peer": {
                "a": { "DNSName": "nas.tail1.ts.net.", "OS": "linux", "Online": false,
                       "TailscaleIPs": ["100.101.1.3"] },
                "b": { "DNSName": "box.tail1.ts.net.", "OS": "linux", "Online": true,
                       "TailscaleIPs": ["100.101.1.2"], "sshHostKeys": ["ssh-ed25519 AAAA"] },
                "c": { "DNSName": "phone.tail1.ts.net.", "OS": "iOS", "Online": true,
                       "TailscaleIPs": ["100.101.1.4"] },
                "d": { "DNSName": "old.tail1.ts.net.", "OS": "linux", "Expired": true },
                "e": { "DNSName": "se-1.mullvad.ts.net.", "Online": true,
                       "TailscaleIPs": ["100.101.1.5"] },
                "f": { "HostName": "bare" },
                "g": { "DNSName": "shared.other.ts.net.", "OS": "linux", "Online": true,
                       "TailscaleIPs": ["100.101.1.6"], "ShareeNode": true },
                "h": { "DNSName": "attic.tail1.ts.net.", "OS": "macOS", "Online": true,
                       "TailscaleIPs": ["100.101.1.7"] }
            }
        })
    }

    // TSC-FR-IUPB, TSC-FR-XPVI, TSC-FR-TJLA: the own addresses, and the computers
    // that the author can connect to, with those that are online first.
    #[test]
    fn a_tailnet_gives_its_computers() {
        let tailnet = read(&running().to_string());
        assert_eq!(tailnet.addresses[0].to_string(), "100.101.1.1");
        assert_eq!(
            (tailnet.name.as_str(), tailnet.suffix.as_str()),
            ("laptop.tail1.ts.net", "tail1.ts.net")
        );
        let host = |name: &str, os: &str, online: bool, ssh: bool| {
            json!({
                "name": name, "address": format!("{name}.tail1.ts.net"), "os": os,
                "online": online, "tailscaleSsh": ssh
            })
        };
        // The contract of the command.
        let listed = Listed { state: tailnet.state, computers: tailnet.computers };
        assert_eq!(
            serde_json::to_value(listed).unwrap(),
            json!({
                "state": "running",
                "computers": [
                    host("attic", "macOS", true, false),
                    host("box", "linux", true, true),
                    host("nas", "linux", false, false),
                ]
            })
        );

        let mut unnamed = running();
        unnamed["CurrentTailnet"]["MagicDNSEnabled"] = json!(false);
        assert_eq!(read(&unnamed.to_string()).computers[1].address, "100.101.1.2");
    }

    // TSC-FR-IUPB: the vendor can change its answer, and that is no error.
    #[test]
    fn each_answer_gives_a_state() {
        for (answer, state) in [
            (r#"{"BackendState":"Stopped","Self":null,"Peer":null}"#, State::Stopped),
            (r#"{"BackendState":"NeedsLogin"}"#, State::NeedsSignIn),
            (r#"{"BackendState":"NeedsMachineAuth"}"#, State::NeedsSignIn),
            (r#"{"BackendState":"Running"}"#, State::Running),
            (r#"{"BackendState":7,"Peer":[1]}"#, State::Unknown),
            ("[]", State::Unknown),
            ("The Tailscale GUI failed to start", State::Unknown),
        ] {
            let tailnet = read(answer);
            assert_eq!(tailnet.state, state, "{answer}");
            assert!(tailnet.computers.is_empty() && tailnet.addresses.is_empty(), "{answer}");
        }
    }

    // TSC-FR-GULX, TSC-FR-IUPB, TSC-FR-UURQ: the program is only asked for its
    // state, and as a command, so that it opens no window.
    #[cfg(unix)]
    #[test]
    fn the_program_is_only_asked_for_its_state() {
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir().unwrap();
        let folders = [folder.path().to_path_buf()];
        let asked = || ask(find_in(&folders), Duration::from_secs(30)).state;
        assert_eq!(asked(), State::NotInstalled);
        let program = folder.path().join("tailscale");
        for (body, state) in [
            (
                r#"[ "$TAILSCALE_BE_CLI $*" = "1 status --json" ] && echo '{"BackendState":"Running"}'"#,
                State::Running,
            ),
            ("exit 1", State::Stopped),
            ("echo something else", State::Unknown),
        ] {
            std::fs::write(&program, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&program, PermissionsExt::from_mode(0o755)).unwrap();
            assert_eq!(asked(), state, "{body}");
        }
    }

    // TSC-FR-FTCF: only a host of the tailnet, and only where Tailscale here is
    // the cause.
    #[test]
    fn tailscale_explains_only_the_hosts_of_the_tailnet() {
        let suffix = "net.example.com".to_string();
        let stopped = Tailnet { state: State::Stopped, suffix, ..Default::default() };
        for (host, explained) in [
            ("100.64.0.1", true),
            ("100.127.255.255", true),
            ("100.128.0.1", false),
            ("100.63.0.1", false),
            ("192.168.1.7", false),
            ("fd7a:115c:a1e0::53", true),
            ("fd7a:115c:a1e1::53", false),
            ("Box.tail1.ts.net.", true),
            ("ts.net", false),
            ("nots.net", false),
            ("box.net.example.com", true),
            ("example.com", false),
        ] {
            assert_eq!(explain(host, &stopped).is_some(), explained, "{host}");
        }
        for (state, explained) in [
            (State::NeedsSignIn, true),
            (State::Running, false),
            (State::NotInstalled, false),
            (State::Unknown, false),
        ] {
            let tailnet = Tailnet { state, ..Default::default() };
            assert_eq!(explain("100.64.0.1", &tailnet).is_some(), explained, "{state:?}");
        }
    }
}
