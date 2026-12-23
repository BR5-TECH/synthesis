//! The user-data of a provisioned VM: key-only login, the bootstrap host key,
//! and the watchdog. It holds no token and no client private key
//! (CPV-FR-NOSC, CPV-FR-WDOG).

use super::keys::KeyPair;

/// The file the application touches each minute (CPV-FR-HBEA).
pub const HEARTBEAT_FILE: &str = "/var/lib/synthesis/heartbeat";
/// The file the watchdog touches while a turn session runs.
pub const ACTIVE_FILE: &str = "/var/lib/synthesis/active";
/// The prefix of each turn session name.
pub const SESSION_PREFIX: &str = "synth-";

/// The watchdog script. It powers the VM off when the application is silent
/// and no turn ran for the idle time, or when the VM is older than its maximum
/// lifetime.
pub fn watchdog(idle_minutes: u32, lifetime_minutes: u32) -> String {
    format!(
        r#"#!/bin/sh
now=$(date +%s)
born=$(stat -c %Y /var/lib/synthesis/born 2>/dev/null || echo "$now")
beat=$(stat -c %Y {HEARTBEAT_FILE} 2>/dev/null || echo "$born")
if tmux ls 2>/dev/null | grep -q '^{SESSION_PREFIX}'; then touch {ACTIVE_FILE}; fi
ran=$(stat -c %Y {ACTIVE_FILE} 2>/dev/null || echo "$born")
if [ $((now - born)) -ge {lifetime} ] || {{ [ $((now - beat)) -ge {idle} ] && [ $((now - ran)) -ge {idle} ]; }}; then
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

/// The `#cloud-config` document of one VM.
pub fn user_data(host_key: &KeyPair, idle_minutes: u32, lifetime_minutes: u32) -> String {
    format!(
        r#"#cloud-config
ssh_pwauth: false
ssh_deletekeys: true
ssh_genkeytypes: [ed25519]
ssh_keys:
  ed25519_private: |
{private}  ed25519_public: {public}
write_files:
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
runcmd:
  - mkdir -p /var/lib/synthesis
  - touch /var/lib/synthesis/born
  - systemctl daemon-reload
  - systemctl enable --now synthesis-watchdog.timer
"#,
        private = indent(host_key.private.expose(), 4),
        public = host_key.public,
        script = indent(&watchdog(idle_minutes, lifetime_minutes), 6),
    )
}

/// CPV-FR-ROTA: replace the injected host key with one the VM generates, and
/// print its public line. The SSH server restarts after the answer is sent.
pub const ROTATE_HOST_KEY: &str = r#"set -e
cd /etc/ssh
rm -f ssh_host_*
ssh-keygen -q -t ed25519 -N '' -f /etc/ssh/ssh_host_ed25519_key
(systemctl reload ssh 2>/dev/null || systemctl reload sshd 2>/dev/null || systemctl restart ssh 2>/dev/null) >/dev/null 2>&1
cat ssh_host_ed25519_key.pub"#;
