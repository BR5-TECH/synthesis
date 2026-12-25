# The host of `real_setup.rs`: a new server with an SSH server and nothing that a
# run needs. `author` has a `sudo` that asks for no password, and `guest` has none.
FROM ubuntu:24.04
RUN apt-get update && apt-get install -y --no-install-recommends \
      ca-certificates dbus-user-session iptables libpam-systemd openssh-server procps sudo \
      systemd systemd-sysv \
  && rm -rf /var/lib/apt/lists/* \
  && for user in author guest; do \
       useradd --create-home --shell /bin/bash "$user" && install -d -m 700 -o "$user" "/home/$user/.ssh"; \
     done \
  && echo 'author ALL=(ALL) NOPASSWD:ALL' >/etc/sudoers.d/author \
  && printf 'PasswordAuthentication no\nMaxAuthTries 3\n' >/etc/ssh/sshd_config.d/host.conf \
  && systemctl disable ssh.socket && systemctl enable ssh.service
VOLUME /var/lib/docker /var/lib/containerd
STOPSIGNAL SIGRTMIN+3
CMD ["/sbin/init"]
