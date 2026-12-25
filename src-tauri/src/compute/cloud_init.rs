//! The user-data of a provisioned VM: key-only login, the bootstrap host key,
//! and the watchdog. It holds no token and no client private key
//! (CPV-FR-NOSC, CPV-FR-WDOG).

use super::keys::KeyPair;

/// The file the application touches each minute (CPV-FR-HBEA).
pub const HEARTBEAT_FILE: &str = "/var/lib/synthesis/heartbeat";
/// The file the watchdog touches while a turn session runs.
pub const ACTIVE_FILE: &str = "/var/lib/synthesis/active";
/// CPV-FR-WTWS: the file with the end of the rescue time, in Unix seconds.
pub const ENDS_FILE: &str = "/var/lib/synthesis/ends";
/// The prefix of each turn session name.
pub const SESSION_PREFIX: &str = "synth-";

/// The watchdog script. It powers the VM off when the application is silent
/// and no turn ran for the idle time, or when the VM is older than its maximum
/// lifetime and has no rescue time. After a boot it waits, so that the
/// application can reach a VM that it powered on.
pub fn watchdog(idle_minutes: u32, lifetime_minutes: u32) -> String {
    format!(
        r#"#!/bin/sh
up=$(cut -d. -f1 "${{UPTIME_FILE:-/proc/uptime}}" 2>/dev/null || echo 300)
[ "$up" -ge 300 ] || exit 0
now=$(date +%s)
born=$(stat -c %Y /var/lib/synthesis/born 2>/dev/null || echo "$now")
beat=$(stat -c %Y {HEARTBEAT_FILE} 2>/dev/null || echo "$born")
if tmux ls 2>/dev/null | grep -q '^{SESSION_PREFIX}'; then touch {ACTIVE_FILE}; fi
ran=$(stat -c %Y {ACTIVE_FILE} 2>/dev/null || echo "$born")
ends=$((born + {lifetime}))
later=$(cat {ENDS_FILE} 2>/dev/null)
if [ "${{later:-0}}" -gt "$ends" ] 2>/dev/null; then ends=$later; fi
if [ "$now" -ge "$ends" ] || {{ [ $((now - beat)) -ge {idle} ] && [ $((now - ran)) -ge {idle} ]; }}; then
  ${{POWEROFF:-poweroff}}
fi
"#,
        lifetime = u64::from(lifetime_minutes) * 60,
        idle = u64::from(idle_minutes) * 60,
    )
}

fn indent(text: &str, spaces: usize) -> String {
    let pad = " ".repeat(spaces);
    text.lines().map(|line| format!("{pad}{line}\n")).collect()
}

/// The `#cloud-config` document of the VM of a run.
pub fn user_data(host_key: &KeyPair, idle_minutes: u32, lifetime_minutes: u32) -> String {
    format!(
        r#"{base}write_files:
  - path: /usr/local/sbin/synthesis-watchdog
    permissions: '0755'
    content: |
{script}  - path: /etc/systemd/system/synthesis-watchdog.service
    content: |
      [Service]
      Type=oneshot
      ExecStart=/usr/local/sbin/synthesis-watchdog
  - path: /etc/systemd/system/synthesis-watchdog.timer
    content: |
      [Timer]
      OnBootSec=60
      OnUnitActiveSec=60
      [Install]
      WantedBy=timers.target
{BORN}  - systemctl daemon-reload
  - systemctl enable --now synthesis-watchdog.timer
"#,
        base = base(host_key),
        script = indent(&watchdog(idle_minutes, lifetime_minutes), 6),
    )
}

/// CLH-FR-BLBQ: the document of a cloud host. It has no watchdog, because nothing
/// but the author ends the VM.
pub fn host_user_data(host_key: &KeyPair) -> String {
    format!("{}{BORN}", base(host_key))
}

/// CPV-FR-BOOT: what each VM has, a login with a key alone and the host key.
fn base(host_key: &KeyPair) -> String {
    format!(
        r#"#cloud-config
ssh_pwauth: false
ssh_deletekeys: true
ssh_genkeytypes: [ed25519]
ssh_keys:
  ed25519_private: |
{private}  ed25519_public: {public}
"#,
        private = indent(host_key.private.expose(), 4),
        public = host_key.public,
    )
}

/// The mark that the start-up configuration came to its end.
const BORN: &str = "runcmd:
  - mkdir -p /var/lib/synthesis
  - touch /var/lib/synthesis/born
";

/// CPV-FR-ROTA: replace the injected host key with one the VM generates, and
/// print its public line. The SSH server restarts after the answer is sent.
pub const ROTATE_HOST_KEY: &str = r#"set -e
cd /etc/ssh
rm -f ssh_host_*
ssh-keygen -q -t ed25519 -N '' -f /etc/ssh/ssh_host_ed25519_key
(systemctl reload ssh 2>/dev/null || systemctl reload sshd 2>/dev/null || systemctl restart ssh 2>/dev/null) >/dev/null 2>&1
cat ssh_host_ed25519_key.pub"#;
