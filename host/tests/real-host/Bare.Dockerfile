# The host of `real_setup.rs`: a new server with an SSH server and nothing that a
# run needs. The `sudo` of `author` asks for no password, the one of `guest` asks for
# it, and `visitor` has none.
ARG BASE=ubuntu:24.04
FROM ${BASE}
RUN apt-get update && apt-get install -y --no-install-recommends \
      ca-certificates dbus-user-session iptables libpam-systemd openssh-server procps sudo \
      systemd systemd-sysv \
  && rm -rf /var/lib/apt/lists/* \
  && for user in author guest visitor; do \
       useradd --create-home --shell /bin/bash "$user" && install -d -m 700 -o "$user" "/home/$user/.ssh"; \
     done \
  && echo 'author ALL=(ALL) NOPASSWD:ALL' >/etc/sudoers.d/author \
  && usermod -aG sudo guest \
  && echo 'guest:open sesame' | chpasswd && echo 'visitor:open sesame' | chpasswd \
  && printf 'PasswordAuthentication no\nMaxAuthTries 3\n' >/etc/ssh/sshd_config.d/host.conf \
  && systemctl disable ssh.socket && systemctl enable ssh.service
VOLUME /var/lib/docker /var/lib/containerd
STOPSIGNAL SIGRTMIN+3
CMD ["/sbin/init"]
