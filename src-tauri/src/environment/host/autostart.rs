//! The start of the service with the computer (RNV-FR-HLOG). It is useful where the
//! key of the secrets is on the host, so runs go on, and where laptops connect
//! directly, because only SSH can start the service.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::Serialize;

use super::home::Home;

const UNIT: &str = "synthesis-host.service";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Autostart {
    On,
    Off,
    /// The computer ends the programs of a user with no login session. The
    /// author can allow them with `loginctl enable-linger`.
    NeedsLinger,
    /// This computer has no user services of systemd.
    NotAvailable,
}

fn unit_text(program: &Path) -> String {
    format!(
        "[Unit]
Description=Synthesis environment service
After=network-online.target

[Service]
ExecStart={} serve
KillMode=process

[Install]
WantedBy=default.target
",
        program.display()
    )
}

fn systemctl(args: &[&str]) -> bool {
    let mut command = Command::new("systemctl");
    command.arg("--user").args(args);
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    command.status().is_ok_and(|status| status.success())
}

fn unit_folder() -> Option<PathBuf> {
    dirs::config_dir().map(|folder| folder.join("systemd/user"))
}

fn lingers() -> bool {
    let user = std::env::var("USER").unwrap_or_default();
    !user.is_empty() && crate::fs::probe_exists(&Path::new("/var/lib/systemd/linger").join(user))
}

/// Whether the computer ends the service when the author logs out. The
/// configuration of systemd says it, and most distributions keep it off.
pub fn ends_with_login() -> bool {
    let text = crate::fs::read_user_text("/etc/systemd/logind.conf", 1024 * 1024);
    cfg!(target_os = "linux") && text.is_some_and(|text| kills(&text)) && !lingers()
}

fn kills(text: &str) -> bool {
    text.lines()
        .filter_map(|line| line.trim().strip_prefix("KillUserProcesses"))
        .filter_map(|rest| rest.trim_start().strip_prefix('='))
        .next_back()
        .is_some_and(|value| matches!(value.trim(), "yes" | "true" | "1" | "on"))
}

impl Autostart {
    /// The author can allow services with no login while this one runs.
    pub fn now(self) -> Self {
        match self {
            Self::NeedsLinger if lingers() => Self::On,
            known => known,
        }
    }
}

/// RNV-FR-UNST: a unit that stays would name a program that can be gone.
fn remove_unit(unit: &Path, systemctl: impl Fn(&[&str]) -> bool) {
    if crate::fs::probe_exists(unit) {
        systemctl(&["disable", UNIT]);
        let _ = crate::fs::remove_private_file(unit);
        systemctl(&["daemon-reload"]);
    }
}

/// Bring the unit of the user in line with what the settings want. With no
/// start wanted, no unit stays (RNV-FR-UNST).
pub fn follow(home: &Home, wanted: bool) -> Autostart {
    // Another folder is a test, or a second environment that the user starts.
    if !cfg!(target_os = "linux") || !home.is_usual() {
        return Autostart::NotAvailable;
    }
    let Some(folder) = unit_folder() else { return Autostart::NotAvailable };
    let unit = folder.join(UNIT);
    if !wanted {
        remove_unit(&unit, systemctl);
        return Autostart::Off;
    }
    if !systemctl(&["show-environment"]) {
        return Autostart::NotAvailable;
    }
    if !lingers() {
        // Many computers let a user do this for the own account.
        let _ = Command::new("loginctl")
            .args(["--no-ask-password", "enable-linger"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let program = home.path().join("bin/current/synthesis-host");
    if crate::fs::write_user_unit(&unit, &unit_text(&program)).is_err() {
        return Autostart::NotAvailable;
    }
    systemctl(&["daemon-reload"]);
    match (systemctl(&["enable", UNIT]), lingers()) {
        (true, true) => Autostart::On,
        (true, false) => Autostart::NeedsLinger,
        _ => Autostart::NotAvailable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // RNV-FR-UNST: systemd forgets the unit before the file goes, and a computer
    // with no unit is not asked.
    #[test]
    fn a_start_that_is_not_wanted_leaves_no_unit() {
        let folder = tempfile::tempdir().unwrap();
        let unit = folder.path().join(UNIT);
        crate::fs::write_user_unit(&unit, &unit_text(Path::new("/gone"))).unwrap();
        let asked = std::cell::RefCell::new(Vec::new());
        let systemctl = |args: &[&str]| {
            asked.borrow_mut().push((args.join(" "), crate::fs::probe_exists(&unit)));
            true
        };
        remove_unit(&unit, systemctl);
        remove_unit(&unit, systemctl);
        assert_eq!(
            *asked.borrow(),
            [
                ("disable synthesis-host.service".to_string(), true),
                ("daemon-reload".to_string(), false)
            ]
        );
    }

    // RNV-FR-HLOG: the last value of the option counts, and a comment is none.
    #[test]
    fn the_login_configuration_tells_if_the_service_ends() {
        for (text, expected) in [
            ("[Login]\n#KillUserProcesses=yes\n", false),
            ("[Login]\nKillUserProcesses=yes\n", true),
            ("KillUserProcesses=yes\nKillUserProcesses = no\n", false),
            ("", false),
        ] {
            assert_eq!(kills(text), expected, "{text}");
        }
        let unit = unit_text(Path::new("/home/me/.synthesis-host/bin/current/synthesis-host"));
        assert!(
            unit.contains("ExecStart=/home/me/.synthesis-host/bin/current/synthesis-host serve\n")
        );
    }
}
