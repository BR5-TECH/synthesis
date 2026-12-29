# Synthesis agent image — Claude Code (AVI-FR-01).
#
# The container the agent-CLI executor launches when a project resolves to
# Claude Code. It holds one vendor CLI, the packages repository work actually
# needs, one headless browser to look at an interface with, and nothing else
# (AVI-FR-02, AVI-FR-16).
#
# AVI-FR-05: the base is pinned by digest, not by tag, so a rebuild a year from
# now reproduces this foundation rather than whatever `26-trixie-slim` has
# come to mean by then.
#
# AVI-FR-DHCF: Debian 13 (trixie), because the work links a prebuilt ONNX
# Runtime archive (`ort-sys`, under the embeddings index) that calls glibc 2.38
# functions. On an older C library the application build does not link.
FROM node:26-trixie-slim@sha256:a74d637856659a6f5bb7e8e815a0c9c0be1901711ae0d0279c1e8a53e8d0c27e

# AVI-FR-02: CA certificates because the agent reaches its vendor's service over
# TLS, curl because the vendor CLI shells out to it, and Python because
# repository work asks for it directly — a script to run, a test suite to
# start, a tool that is written in it. `python3-pip` and `python3-venv` come
# with the interpreter, so an agent can install what a task needs into an
# environment of its own: Debian marks the system environment
# externally-managed, and a virtual environment is the answer to that rather
# than a flag that overrides it.
#
# The interpreter's version is not named here. It is the one the pinned base
# digest carries (Python 3.13 today), which is the reproducibility argument
# AVI-FR-05 already makes for the rest of this layer.
#
# The `lib*` packages and `fonts-liberation` are the browser's floor
# (AVI-FR-16): the shared libraries the Chromium build below links against, and
# one font family, because a browser with no font draws a page of empty boxes
# and a screenshot of that tells an agent nothing. They are named here rather
# than installed by `playwright install-deps`, which brings its whole tool set —
# Xvfb, fonts for every writing system, 109 packages — into an image that runs
# one headless browser and has no display server at all.
#
# `build-essential` is the Rust toolchain's floor (AVI-FR-17). `rustc` compiles
# to object code and then calls a C linker to make a program out of it, so a
# Rust compiler without a linker cannot produce a binary at all. The C
# compiler, the linker, and the C library headers arrive together in that one
# package.
#
# `pkg-config`, `libssl-dev`, and `libwebkit2gtk-4.1-dev` are the *native* floor
# under that Rust toolchain. A Rust crate that binds a system library does not
# carry that library: its `-sys` build script asks `pkg-config` where the
# headers are and stops the build when the answer is missing. The application
# this image builds is a desktop shell, so `tauri` pulls `glib-sys`,
# `gobject-sys`, and the GTK and WebKit bindings under them, and its Git support
# pulls `openssl-sys` and `libssh2-sys`. Without these three, `cargo check`
# stops inside a transitive build script before it reads one line of the
# repository's own code — which is a compiler that reports its version and can
# compile nothing the work is made of.
#
# The `-dev` packages, not stub `.pc` files. A stub gets a build past
# `pkg-config` and then measures the code against libraries that are not
# installed, which is a pass that means nothing. These three are the smallest
# set that makes `cargo test` compile, link, and run.
#
# `tmux` is the terminal multiplexer of AVI-FR-HKWD. The persistent-session
# tests of the application start a real tmux server, and a turn runs as a UID
# that cannot install a package. No version is named: the pinned base carries
# tmux 3.5a, and the application needs 3.2 or later.
#
# Nothing beyond those floors: no editor, no second agentic CLI, and no
# Synthesis source.
#
# `mold` is the linker of AVI-FR-NFFO. The Rust toolchain layer below makes
# Cargo use it.
#
# Git is part of the floor (AVI-FR-02). A turn that revises or judges a change
# set has to know what changed in it, and the only alternative to asking Git is
# reading every file of the working copy whole — which costs more than the
# judgement itself and grows with the size of the project rather than with the
# size of the change.
#
# The image grants nothing by carrying the binary. What it can reach is decided
# by the invocation: the executor mounts a run's repository metadata read-only
# for the turns entitled to it, and masks that metadata for the semantic-rebase
# turn, which reaches no Git capability at all
# (`../../../specifications/tools/EAC-execute-agent-cli.md` EAC-FR-41,
# EAC-FR-FNFV). Keeping that decision in one place is why it is not made here.
RUN apt-get update \
    && apt-get install --no-install-recommends --yes \
        build-essential \
        ca-certificates \
        curl \
        fonts-liberation \
        git \
        libasound2t64 \
        libatk-bridge2.0-0t64 \
        libatk1.0-0t64 \
        libatspi2.0-0t64 \
        libcairo2 \
        libcups2t64 \
        libdbus-1-3 \
        libdrm2 \
        libgbm1 \
        libglib2.0-0t64 \
        libnspr4 \
        libnss3 \
        libpango-1.0-0 \
        libssl-dev \
        libwebkit2gtk-4.1-dev \
        libx11-6 \
        libxcb1 \
        libxcomposite1 \
        libxdamage1 \
        libxext6 \
        libxfixes3 \
        libxkbcommon0 \
        libxrandr2 \
        mold \
        pkg-config \
        python3 \
        python3-pip \
        python3-venv \
        tmux \
    && rm -rf /var/lib/apt/lists/*

# AVI-FR-17: the language toolchains the work is written in — Rust, and the
# Node side's package manager and TypeScript compiler. An agent asked to change
# a crate or a module has to build what it changed and read what the build says
# about it. Without a compiler it can only describe an edit, which is the same
# gap the missing browser of AVI-FR-16 was.
#
# Each is pinned to an exact version, for the reason AVI-FR-06 pins the vendor
# CLI: a rebuild of an unchanged definition must produce the same toolchain.
# `rustup-init` is the one part of this image that arrives over the network
# without a digest of its own, so it is fetched by version from the archive and
# checked against a recorded SHA-256 before it is allowed to run. The build
# stops on an architecture this file has no checksum for, rather than falling
# back to an unverified download.
#
# The Rust toolchain lives in `/usr/local`, not in a home directory, for the
# reason the browser does: the executor launches a container as the host user's
# UID (EAC-FR-14), and that UID has no account in this image. `RUSTUP_HOME` and
# `CARGO_HOME` name the two paths, and their *directories* are writable by every
# user, which the browser path deliberately is not: Cargo writes its registry
# index and its package cache into `CARGO_HOME` on every build, and rustup
# writes a toolchain there when a repository's `rust-toolchain.toml` asks for a
# version this image does not carry.
#
# Directories only, not `-R`. Everything those two write is a new file or a new
# directory, which needs its parent writable and nothing else, so a recursive
# `a+w` would add nothing but a compiler an agent can overwrite. Both values are
# container paths, so AVI-FR-10 is unaffected.
ARG RUST_VERSION=1.101.0
ARG RUSTUP_VERSION=1.29.0
ENV RUSTUP_HOME=/usr/local/rustup \
    CARGO_HOME=/usr/local/cargo
RUN set -eux; \
    arch="$(dpkg --print-architecture)"; \
    case "$arch" in \
        amd64) \
            target='x86_64-unknown-linux-gnu'; \
            sha256='4acc9acc76d5079515b46346a485974457b5a79893cfb01112423c89aeb5aa10'; \
            ;; \
        arm64) \
            target='aarch64-unknown-linux-gnu'; \
            sha256='9732d6c5e2a098d3521fca8145d826ae0aaa067ef2385ead08e6feac88fa5792'; \
            ;; \
        *) \
            echo "no rustup-init checksum recorded for architecture $arch" >&2; \
            exit 1; \
            ;; \
    esac; \
    curl --fail --silent --show-error --location \
        --output /tmp/rustup-init \
        "https://static.rust-lang.org/rustup/archive/${RUSTUP_VERSION}/${target}/rustup-init"; \
    echo "${sha256}  /tmp/rustup-init" | sha256sum --check --strict -; \
    chmod +x /tmp/rustup-init; \
    /tmp/rustup-init -y --no-modify-path --profile minimal \
        --default-toolchain "${RUST_VERSION}" \
        --component rustfmt --component clippy; \
    rm /tmp/rustup-init; \
    find "${RUSTUP_HOME}" "${CARGO_HOME}" -type d -exec chmod a+w {} +; \
    /usr/local/cargo/bin/rustc --version; \
    /usr/local/cargo/bin/cargo --version

# AVI-FR-NFFO: Cargo links through `mold`, not through GNU `ld`. A check in a
# turn compiles one changed crate and then links the whole test binary again,
# and GNU `ld` writes that binary through the mount of the working tree. For a
# large crate that link is most of each check: more than seven minutes with
# GNU `ld` against less than forty seconds with `mold`, measured in a
# graduation sandbox on 2026-11-15.
#
# The linker is set in Cargo's own configuration in `CARGO_HOME`, which has the
# lowest precedence of all Cargo configuration. A repository that names its own
# `linker` keeps it. The file sets no `rustflags`, because a `rustflags` key for
# a target makes Cargo ignore the `build.rustflags` of a repository; the
# wrapper passes every argument of `rustc` through and adds `-fuse-ld=mold`
# last. The C compiler obeys the last `-fuse-ld`, and on x86_64 `rustc` can
# itself pass `-fuse-ld=lld`, its default linker since Rust 1.90.
RUN set -eux; \
    printf '#!/bin/sh\nexec cc "$@" -fuse-ld=mold\n' > /usr/local/bin/cc-mold; \
    chmod 0755 /usr/local/bin/cc-mold; \
    printf '%s\n' \
        '# AVI-FR-NFFO: link every Linux target through mold.' \
        '[target.x86_64-unknown-linux-gnu]' \
        'linker = "/usr/local/bin/cc-mold"' \
        '' \
        '[target.aarch64-unknown-linux-gnu]' \
        'linker = "/usr/local/bin/cc-mold"' \
        > "${CARGO_HOME}/config.toml"; \
    mold --version

# AVI-FR-NEGK: the `task` runner (go-task), because a repository can name its
# checks as tasks, and a turn that cannot run them cannot run the checks as the
# project defines them. It is fetched by version from the release archive and
# checked against the SHA-256 the release publishes, on the terms of the Rust
# installer above. An architecture with no recorded checksum stops the build.
ARG TASK_VERSION=3.54.0
RUN set -eux; \
    arch="$(dpkg --print-architecture)"; \
    case "$arch" in \
        amd64) sha256='680859dbb4d881a9c72d4d9a8f510825450849af8567deacd7302c01124416fb' ;; \
        arm64) sha256='d7189d439d4a6058e39e1b2acd7c8b27acd4856691b408f23b242e4294e1df5b' ;; \
        *) echo "no go-task checksum recorded for architecture $arch" >&2; exit 1 ;; \
    esac; \
    curl --fail --silent --show-error --location \
        --output /tmp/task.tar.gz \
        "https://github.com/go-task/task/releases/download/v${TASK_VERSION}/task_linux_${arch}.tar.gz"; \
    echo "${sha256}  /tmp/task.tar.gz" | sha256sum --check --strict -; \
    tar -xzf /tmp/task.tar.gz -C /usr/local/bin task; \
    chmod 0755 /usr/local/bin/task; \
    rm /tmp/task.tar.gz; \
    /usr/local/bin/task --version

# AVI-FR-PBVT: `cargo-nextest`, because the repository runs its Rust tests with
# `cargo nextest run`, which stops a test that runs past its limit. It is
# fetched by version from the release archive and checked against the SHA-256
# the release publishes, on the terms of the go-task runner above.
ARG NEXTEST_VERSION=0.9.150
RUN set -eux; \
    arch="$(dpkg --print-architecture)"; \
    case "$arch" in \
        amd64) target='x86_64-unknown-linux-gnu'; \
            sha256='b0959bc64232974224cf9fb22c915845398c0e8668fa7831eb5b43fb1eef781f' ;; \
        arm64) target='aarch64-unknown-linux-gnu'; \
            sha256='9164568e9840c6509177086828ac7d3178c2d8feb0658b4d2bff62fa620e98c8' ;; \
        *) echo "no cargo-nextest checksum recorded for architecture $arch" >&2; exit 1 ;; \
    esac; \
    curl --fail --silent --show-error --location \
        --output /tmp/cargo-nextest.tar.gz \
        "https://github.com/nextest-rs/nextest/releases/download/cargo-nextest-${NEXTEST_VERSION}/cargo-nextest-${NEXTEST_VERSION}-${target}.tar.gz"; \
    echo "${sha256}  /tmp/cargo-nextest.tar.gz" | sha256sum --check --strict -; \
    tar -xzf /tmp/cargo-nextest.tar.gz -C /usr/local/bin cargo-nextest; \
    chmod 0755 /usr/local/bin/cargo-nextest; \
    rm /tmp/cargo-nextest.tar.gz; \
    /usr/local/bin/cargo-nextest nextest --version

# AVI-FR-17: pnpm because it is the package manager the work uses, and the
# TypeScript compiler because a change to a typed module is unchecked until
# `tsc` has read it. Both are installed globally by npm, which the base image
# already carries, so neither adds a package manager of its own.
ARG PNPM_VERSION=11.21.0
ARG TYPESCRIPT_VERSION=5.8.3
RUN npm install --global --no-fund --no-audit \
        "pnpm@${PNPM_VERSION}" \
        "typescript@${TYPESCRIPT_VERSION}" \
    && npm cache clean --force

# AVI-FR-RZFR: the OpenSpec CLI, because an agent in a project that uses
# OpenSpec follows instructions that call `openspec`. An exact version, the same
# in both images, installed globally by npm like the two above.
# AVI-FR-NFNR: its telemetry is off in every container.
ARG OPENSPEC_VERSION=1.17.0
RUN npm install --global --no-fund --no-audit \
        "@fission-ai/openspec@${OPENSPEC_VERSION}" \
    && npm cache clean --force
ENV OPENSPEC_TELEMETRY=0

# AVI-FR-06: an exact version, never a floating tag. This is the `cli_version`
# `manifest.toml` records, and `make verify` is what catches the two drifting
# apart.
ARG CLAUDE_CODE_VERSION=2.1.358
RUN npm install --global --no-fund --no-audit \
        "@anthropic-ai/claude-code@${CLAUDE_CODE_VERSION}" \
    && npm cache clean --force

# AVI-FR-16: a browser, so work on an interface can be seen rather than guessed
# at. An agent that changes a view and cannot open it has only the diff to
# report, and a screenshot is the difference between "the button is there" and
# "the code that draws the button is there".
#
# Playwright is what drives it, pinned to an exact version for the reason
# AVI-FR-06 pins the vendor CLI: the browser build a version installs is that
# version's own, and a floating install would put a different browser in a
# rebuild of an unchanged definition. Chromium alone — one engine is what
# checking a view needs, and each of the others is another 300 MB.
ARG PLAYWRIGHT_VERSION=1.62.1

# The browser is installed to a fixed path, not to a home cache. This layer runs
# as root, so a default install would land in root's own cache, which the UID
# the executor supplies (EAC-FR-14) cannot read. `PLAYWRIGHT_BROWSERS_PATH`
# names a path outside any home instead, and `a+rX` makes it readable and
# executable for whatever UID the launch supplies.
#
# That path is deliberately not writable by that user: the browser is part of
# the image, at the version this file pins. A task that needs a different build
# of it points `PLAYWRIGHT_BROWSERS_PATH` at a directory of its own under
# `/workspace`, which is where a task's own downloads belong.
#
# Its value, like that of every other `ENV` in this image, is a container path
# this file chose. AVI-FR-10 keeps every credential out of every layer, and an
# environment variable is a layer.
ENV PLAYWRIGHT_BROWSERS_PATH=/opt/ms-playwright
RUN npm install --global --no-fund --no-audit \
        "playwright@${PLAYWRIGHT_VERSION}" \
    && playwright install chromium \
    && chmod -R a+rX /opt/ms-playwright \
    && npm cache clean --force

# `HOME`, `PNPM_HOME`, and `PATH` are set here rather than left to the runtime.
# A container runtime derives a home directory from the passwd entry of the
# user it starts, and the host UID the executor supplies (EAC-FR-14) has no
# entry in this image — so `$HOME` would be `/`, which nothing may write. The
# vendor CLI's own scratch state, npm's cache, and pnpm's package store all
# land under `$HOME`, and each of them fails on a home it cannot write.
# Naming the directory here, and making it writable for whatever UID the launch
# supplies, is what keeps all three working; the container belongs to one agent
# alone, so a home every user can write is not a boundary being crossed.
#
# `PNPM_HOME` is pnpm's own directory, and pnpm refuses a global install unless
# the `bin` directory below it is on `PATH` — so that directory is on `PATH`
# here, next to Cargo's, which is what puts `cargo`, `rustc`, `rustfmt`, and
# `clippy` in reach without a path in front of them.
#
# Every one of these values is a container path. AVI-FR-10 is unaffected.
ENV HOME=/home/agent \
    PNPM_HOME=/home/agent/.local/share/pnpm \
    PATH=/usr/local/cargo/bin:/home/agent/.local/share/pnpm/bin:$PATH

# AVI-FR-WWVY: a full check suite runs longer than the CLI's default Bash limit
# of ten minutes, and a command that stops making progress must give the turn
# back within 15 minutes. An agent that hits the limit starts a background job
# and polls it, and a background job keeps the CLI alive after its answer.
ENV BASH_DEFAULT_TIMEOUT_MS=900000 \
    BASH_MAX_TIMEOUT_MS=900000

# AVI-FR-03: a non-root user at the fixed UID/GID `manifest.toml` records. The
# executor maps the host user onto these (EAC-FR-14), which is what keeps a file
# the agent creates in the mounted worktree owned by the person who launched it.
#
# The home directory matters beyond tidiness: it is where the vendor CLI writes
# its own scratch state, and it must exist and be writable or the CLI fails on
# its first run inside a read-only-rooted container.
RUN groupadd --gid 10001 agent \
    && useradd --uid 10001 --gid 10001 --create-home --home-dir /home/agent agent \
    && mkdir -p /home/agent/.local/share/pnpm/bin \
    && chown -R 10001:10001 /home/agent \
    && chmod -R a+rwX /home/agent

# AVI-FR-11: `/workspace` is where the executor mounts the execution directory.
# Created and owned here so a bind mount lands on a directory the agent user can
# already write, rather than one root owns.
RUN mkdir -p /workspace && chown 10001:10001 /workspace

USER 10001:10001
WORKDIR /workspace

# AVI-FR-11: no VOLUME and no EXPOSE — what a container can reach is decided by
# the invocation, never partly by the image.
#
# AVI-FR-04: the vendor CLI is the entrypoint, so the arguments the executor
# generates are the CLI's own and nothing wraps or rewrites them.
ENTRYPOINT ["claude"]
