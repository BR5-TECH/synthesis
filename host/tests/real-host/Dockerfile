# The host of `real_host.rs`: systemd, an SSH server, a Docker daemon, and Git, as
# a server of an author has them.
FROM ubuntu:24.04
RUN apt-get update && apt-get install -y --no-install-recommends \
      ca-certificates dbus-user-session docker.io git iproute2 iptables libpam-systemd \
      openssh-server procps systemd systemd-sysv \
  && rm -rf /var/lib/apt/lists/* \
  && useradd --create-home --shell /bin/bash --groups docker author \
  && mkdir -p /home/author/.ssh /home/author/.local/bin \
  && printf 'PasswordAuthentication no\nAllowUsers author\n' >/etc/ssh/sshd_config.d/host.conf \
  && systemctl disable ssh.socket && systemctl enable ssh.service docker.service
COPY agent/claude /home/author/.local/bin/claude
RUN chmod 755 /home/author/.local/bin/claude \
  && chown -R author:author /home/author && chmod 700 /home/author/.ssh
VOLUME /var/lib/docker /var/lib/containerd
STOPSIGNAL SIGRTMIN+3
CMD ["/sbin/init"]
