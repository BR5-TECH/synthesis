//! The scripts that make a cloud host of a new VM: the user of the service, the
//! end of the login of `root`, the updates, and the stop of an idle VM
//! (CLH-FR-KUXD, CLH-FR-NVHE). No script holds a secret.

use crate::compute::shell::quote;

/// The user of the service of the environment.
pub const HOST_USER: &str = "synthesis";
/// The file that the service touches while it has work. It is below its home
/// folder (`environment/service/activity.rs`).
pub const ACTIVITY_FILE: &str = "active";

/// CLH-FR-NVHE: 30 minutes.
const IDLE_SECONDS: u32 = 30 * 60;

/// As `root`, after the tools are there. `public_key` is the client key of the
/// host. The login of `root` stays, so that a creation that broke off here can
/// begin the step again.
pub fn prepare(public_key: &str, idle_stop: bool) -> String {
    let key = quote(public_key.trim());
    let idle = quote(&idle_script());
    let timer = if idle_stop { "enable --now" } else { "disable --now" };
    format!(
        r#"set -e
export DEBIAN_FRONTEND=noninteractive
user={HOST_USER}
id "$user" >/dev/null 2>&1 || useradd --create-home --shell /bin/bash "$user"
usermod -aG docker "$user"
printf '%s ALL=(ALL) NOPASSWD:ALL\n' "$user" >/etc/sudoers.d/90-synthesis
chmod 440 /etc/sudoers.d/90-synthesis
visudo -cf /etc/sudoers.d/90-synthesis >/dev/null
home=$(getent passwd "$user" | cut -d: -f6)
install -d -m 700 -o "$user" -g "$user" "$home/.ssh"
printf '%s\n' {key} >"$home/.ssh/authorized_keys"
chown "$user:$user" "$home/.ssh/authorized_keys"
chmod 600 "$home/.ssh/authorized_keys"
loginctl enable-linger "$user"
systemctl enable docker >/dev/null 2>&1 || true
apt-get -o DPkg::Lock::Timeout=600 install -y -q unattended-upgrades sudo
printf 'APT::Periodic::Update-Package-Lists "1";\nAPT::Periodic::Unattended-Upgrade "1";\n' >/etc/apt/apt.conf.d/20auto-upgrades
printf '%s' {idle} >/usr/local/sbin/synthesis-idle
chmod 755 /usr/local/sbin/synthesis-idle
cat >/etc/systemd/system/synthesis-idle.service <<'UNIT'
[Service]
Type=oneshot
ExecStart=/usr/local/sbin/synthesis-idle
UNIT
cat >/etc/systemd/system/synthesis-idle.timer <<'UNIT'
[Timer]
OnBootSec=60
OnUnitActiveSec=60
[Install]
WantedBy=timers.target
UNIT
systemctl daemon-reload
systemctl {timer} synthesis-idle.timer >/dev/null 2>&1"#
    )
}

/// As the user of the service: it can do the work of `root`, so `root` needs no
/// login any more. SSH uses the first value of an option, so the name of the file
/// comes before those of the image. A session whose computer is gone ends in 2
/// minutes, so it does not keep the VM on.
pub const LOCK_ROOT: &str = r#"set -e
docker info >/dev/null
sudo -n sh -c '
set -e
printf "%s\n" "PermitRootLogin no" "PasswordAuthentication no" "KbdInteractiveAuthentication no" "ClientAliveInterval 30" "ClientAliveCountMax 4" >/etc/ssh/sshd_config.d/00-synthesis.conf
sshd -t
systemctl reload ssh 2>/dev/null || systemctl reload sshd
sshd -T | grep -qix "permitrootlogin no" || { echo "SSH still permits root." >&2; exit 1; }
'"#;

/// CLH-FR-NVHE: the author turns the stop on or off.
pub fn switch_idle_stop(on: bool) -> String {
    let act = if on { "enable" } else { "disable" };
    format!("sudo -n systemctl {act} --now synthesis-idle.timer")
}

/// The script of the timer, which runs as `root` each minute. The VM is active
/// while the service touches its file, and while a computer has an SSH
/// connection. A service that does not run touches nothing, so a VM with no
/// service stops too. A VM that started a short time ago waits for its laptop.
fn idle_script() -> String {
    format!(
        r#"#!/bin/sh
up=$(cut -d. -f1 "${{UPTIME_FILE:-/proc/uptime}}" 2>/dev/null)
[ "${{up:-0}}" -ge 300 ] || exit 0
state="${{STATE_DIR:-/var/lib/synthesis}}"
service="${{SERVICE_HOME:-/home/{HOST_USER}/.synthesis-host}}"
if ss -Htn state established '( sport = :22 )' 2>/dev/null | grep -q .; then touch "$state/connected"; fi
now=$(date +%s)
last=$((now - up))
for file in "$state/connected" "$service/{ACTIVITY_FILE}"; do
  at=$(date -r "$file" +%s 2>/dev/null || echo 0)
  [ "$at" -le "$last" ] || last=$at
done
[ $((now - last)) -ge {IDLE_SECONDS} ] || exit 0
${{POWEROFF:-poweroff}}
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    // CLH-FR-NVHE, CLH-FR-KUXD: the parts of the setup are valid shell.
    #[cfg(unix)]
    #[test]
    fn each_script_is_valid_shell() {
        for script in [
            prepare("ssh-ed25519 AAAA it's", true),
            LOCK_ROOT.to_string(),
            switch_idle_stop(false),
            idle_script(),
            crate::compute::setup::VERIFY_HOST.to_string(),
        ] {
            let checked = std::process::Command::new("sh").args(["-n", "-c", &script]).output();
            let checked = checked.unwrap();
            assert!(checked.status.success(), "{checked:?}\n{script}");
        }
        assert!(prepare("k", false).contains("disable --now synthesis-idle.timer"));
    }

    // CLH-FR-NVHE: the VM stops 30 minutes after the last sign of work, also with
    // no service, and never in the first 5 minutes after a start.
    #[cfg(unix)]
    #[test]
    fn an_idle_vm_powers_itself_off() {
        const HOUR: u32 = 3600;
        for (name, up, service_ago, connected, stops) in [
            ("a new start", 299, None, "", false),
            ("no sign since the start", HOUR, None, "", true),
            ("a short time since the start", 1000, None, "", false),
            ("a start after the last work", 1000, Some(HOUR), "", false),
            ("work now", HOUR, Some(30), "", false),
            ("work 29 minutes ago", HOUR, Some(29 * 60), "", false),
            ("work 31 minutes ago", HOUR, Some(31 * 60), "", true),
            ("an SSH connection", HOUR, None, "0 0 a:22 b:1", false),
        ] {
            let folder = tempfile::tempdir().unwrap();
            let path = |name: &str| folder.path().join(name);
            let bin = crate::compute::tests::fake_programs(
                folder.path(),
                &[("ss", &format!("#!/bin/sh\necho '{connected}' | grep .\n"))],
            );
            std::fs::write(path("uptime"), format!("{up}.25 1.0\n")).unwrap();
            if let Some(ago) = service_ago {
                std::fs::write(path(ACTIVITY_FILE), "").unwrap();
                let at = std::time::SystemTime::now() - std::time::Duration::from_secs(ago.into());
                std::fs::File::open(path(ACTIVITY_FILE)).unwrap().set_modified(at).unwrap();
            }
            let status = std::process::Command::new("sh")
                .args(["-c", &idle_script()])
                .env("PATH", format!("{}:{}", bin.display(), std::env::var("PATH").unwrap()))
                .env("UPTIME_FILE", path("uptime"))
                .env("STATE_DIR", folder.path())
                .env("SERVICE_HOME", folder.path())
                .env("POWEROFF", format!("touch {}", path("off").display()))
                .status()
                .unwrap();
            assert!(status.success());
            assert_eq!(path("off").exists(), stops, "{name}");
        }
    }
}
