//! AVI-FR-01 … AVI-FR-17 — what the vendor Dockerfiles must say.

use super::*;

/// AVI-FR-01, AVI-FR-05 — one image per executable vendor, each from one base.
#[test]
fn each_vendor_has_an_image_from_one_base() {
    for (vendor, dockerfile) in dockerfiles() {
        let all = directives(dockerfile);
        let from = all.iter().filter(|line| line.starts_with("FROM ")).count();
        assert_eq!(from, 1, "{vendor} must build from exactly one base");
    }
    // Each is a definition of its own, not one file referenced twice.
    let distinct: std::collections::BTreeSet<_> = dockerfiles().map(|(_, file)| file).into();
    assert_eq!(distinct.len(), dockerfiles().len());
    let vendors = crate::tools::agent_exec::cli_agents::runnable();
    assert!(vendors
        .map(|facts| facts.id.replace('_', "-"))
        .eq(dockerfiles().map(|(id, _)| id.to_string())));
}

/// AVI-FR-DHCF — all images build from Debian 13 (trixie). Its glibc is new
/// enough for the prebuilt ONNX Runtime that `ort-sys` links. The exact base is
/// the choice of the Dockerfile's author (AVI-FR-QWVT), and the glibc version
/// is a fact of the built image, so `verify.sh` asks it.
#[test]
fn all_images_build_from_a_trixie_base() {
    let bases: Vec<String> = dockerfiles()
        .iter()
        .map(|(vendor, dockerfile)| {
            directives(dockerfile)
                .into_iter()
                .find(|line| line.starts_with("FROM "))
                .unwrap_or_else(|| panic!("{vendor} names no base"))
                .to_string()
        })
        .collect();
    for base in &bases {
        assert!(
            base.contains("trixie"),
            "a base other than the Debian 13 one AVI-FR-DHCF names: {base}"
        );
    }
}

/// EMB-FR-YGXX — no image sets `RUSTFLAGS` or `CARGO_ENCODED_RUSTFLAGS`. Either
/// one replaces the target flags of `src-tauri/.cargo/config.toml`, so the
/// `fp16` feature would be lost in the image where the aarch64 Linux build
/// runs. That the flag takes effect is shown only by a real aarch64 Linux build
/// from `src-tauri/`; no suite here compiles that target.
#[test]
fn no_image_overrides_the_cargo_target_flags() {
    for (vendor, dockerfile) in dockerfiles() {
        for assignment in env_assignments(dockerfile) {
            let name = assignment.split('=').next().unwrap_or_default();
            assert!(
                name != "RUSTFLAGS" && name != "CARGO_ENCODED_RUSTFLAGS",
                "{vendor} sets {name}, which replaces the fp16 flag of EMB-FR-YGXX"
            );
        }
    }
}

/// The package names of each `npm install` block, each without its `@version`.
///
/// A scoped name keeps its leading `@`. Only the name is read, so an install
/// passes whatever form of version it names (AVI-FR-QWVT).
fn npm_packages(dockerfile: &str) -> Vec<String> {
    let mut packages = Vec::new();
    let mut inside = false;
    let mut previous = String::new();
    for directive in directives(dockerfile) {
        for word in directive.split_whitespace() {
            let word = normalize(word);
            // A bare line continuation, once its backslash is gone.
            if word.is_empty() {
                continue;
            }
            if word == "install" && previous == "npm" {
                inside = true;
            } else if word == "&&" {
                inside = false;
            } else if inside && !word.starts_with('-') {
                let name = word.rsplit_once('@').filter(|(name, _)| !name.is_empty());
                packages.push(name.map_or(word.as_str(), |(name, _)| name).to_string());
            }
            previous = word;
        }
    }
    packages
}

/// AVI-FR-06, AVI-FR-QWVT, AVI-FR-GAJP — each image installs its own vendor's package and
/// no other one. The version is the choice of the Dockerfile's author, so this test
/// does not read it.
#[test]
fn each_image_installs_its_own_vendor_cli() {
    let packages = [
        ("claude-code", "@anthropic-ai/claude-code"),
        ("codex", "@openai/codex"),
        ("mistral-vibe", "/opt/vibe/bin/pip install --no-cache-dir \"mistral-vibe=="),
    ];
    for (vendor, dockerfile) in dockerfiles() {
        for (owner, package) in packages {
            assert_eq!(dockerfile.contains(package), owner == vendor, "{vendor}: {package}");
        }
    }
    // Both programs of Mistral Vibe are on the path, for whatever UID a launch has.
    assert!(VIBE_DOCKERFILE.contains("chmod -R a+rX /opt/vibe"));
    assert!(
        VIBE_DOCKERFILE.contains("ln -s /opt/vibe/bin/vibe /opt/vibe/bin/vibe-acp /usr/local/bin/")
    );
}

/// One Dockerfile word, stripped of everything that is punctuation around it
/// rather than part of it.
///
/// The brackets and commas are why this is a function rather than a `trim`
/// call: `RUN ["apt-get", "install", "git"]` is Docker's exec form, and its
/// tokens arrive as `["apt-get",` and `"git"]`. Trimming quotes alone leaves
/// the bracket in place, so every comparison below would miss a Git install
/// written that way — in a test whose whole purpose is to see one.
fn normalize(word: &str) -> String {
    word.trim_end_matches('\\').trim_matches(['"', '\'', '[', ']', ',', '(', ')']).to_string()
}

/// The package set an `apt-get install` block names, normalized.
///
/// Everything between the `install` word and the end of the block, with the
/// flags, the line continuations, any quoting, and any `=version` pin removed.
/// The pin matters most: this repository pins versions by convention
/// (AVI-FR-06), so `git=1:2.39.5-0+deb12u2` is the likeliest way Git comes
/// back, and a check that compared whole words would not see it.
fn installed_packages(dockerfile: &str) -> Vec<String> {
    /// The system package managers a base image could carry. `npm` is
    /// deliberately absent: the vendor CLI is installed with it, and that
    /// install is AVI-FR-06's business rather than AVI-FR-02's package floor.
    const MANAGERS: [&str; 5] = ["apt-get", "apt", "apk", "dnf", "yum"];

    let mut packages: Vec<String> = Vec::new();
    let mut inside = false;
    let mut previous = String::new();
    for directive in directives(dockerfile) {
        for word in directive.split_whitespace() {
            let word = normalize(word);
            let word = word.as_str();
            // A bare line continuation, once its backslash is gone. It joins
            // two halves of one block rather than ending it.
            if word.is_empty() {
                continue;
            }
            if (word == "install" || word == "add") && MANAGERS.contains(&previous.as_str()) {
                inside = true;
                previous = word.to_string();
                continue;
            }
            previous = word.to_string();
            if !inside {
                continue;
            }
            // `&&` ends the install block; the next command is not part of it.
            if word == "&&" {
                inside = false;
                continue;
            }
            if word.starts_with('-') {
                continue;
            }
            packages.push(word.split('=').next().unwrap_or(word).to_string());
        }
    }
    packages.sort();
    packages
}

/// AVI-FR-16, AVI-FR-HKWD — each image installs exactly the packages AVI-FR-02 names —
/// including Python with `pip` and `venv`, which repository work asks for
/// directly, `build-essential` for the linker the Rust toolchain of AVI-FR-17
/// calls, `mold` for the faster linker of AVI-FR-NFFO, `pkg-config` with the GTK, WebKit, and OpenSSL headers that
/// toolchain's `-sys` build scripts ask it for, and the shared libraries and
/// font the browser of AVI-FR-16 links against, and `tmux` for the
/// persistent-session tests of AVI-FR-HKWD — and Git is not among them.
///
/// The browser's libraries are named one by one rather than left to
/// `playwright install-deps`, which brings a display server and the fonts of
/// every writing system with it — 109 packages into an image that runs one
/// headless browser. Listing them is what lets this assertion see the floor at
/// all: a command that installs an unnamed set is a floor no test can read.
///
/// Both halves in one assertion, because they fail together. A container
/// reaches its own execution directory, the repository that
/// directory belongs to, and nothing else (EAC-FR-13, EAC-FR-ZKMR, EAC-FR-FNFV) and a run's working copy
/// keeps its Git metadata outside that directory, so a Git command in a
/// container could never read the repository it appears to stand in — shipping
/// the binary only lets an agent spend turns on a command that cannot work and
/// report the failure as though it were a fact about the work. The positive
/// half is what stops the removal from taking a line too many with it.
#[test]
fn each_image_installs_exactly_the_packages_avi_names() {
    for (vendor, dockerfile) in dockerfiles() {
        assert_eq!(
            installed_packages(dockerfile),
            [
                "build-essential",
                "ca-certificates",
                "curl",
                "fonts-liberation",
                "git",
                "libasound2t64",
                "libatk-bridge2.0-0t64",
                "libatk1.0-0t64",
                "libatspi2.0-0t64",
                "libcairo2",
                "libcups2t64",
                "libdbus-1-3",
                "libdrm2",
                "libgbm1",
                "libglib2.0-0t64",
                "libnspr4",
                "libnss3",
                "libpango-1.0-0",
                "libssl-dev",
                "libwebkit2gtk-4.1-dev",
                "libx11-6",
                "libxcb1",
                "libxcomposite1",
                "libxdamage1",
                "libxext6",
                "libxfixes3",
                "libxkbcommon0",
                "libxrandr2",
                "mold",
                "pkg-config",
                "python3",
                "python3-pip",
                "python3-venv",
                "tmux"
            ],
            "{vendor} does not install exactly what AVI-FR-02 names"
        );
    }

    // AVI-FR-02: Git arrives by the package floor and by no other route — not
    // copied in from another stage, not fetched, not built. The floor is where
    // the version is the pinned base's, which is the reproducibility argument
    // every other package in that list rests on.
    for (vendor, dockerfile) in dockerfiles() {
        // A multi-line `RUN` is one directive spread over several lines, so the
        // package floor is read as the block it is: a line inside the install
        // list is where Git belongs, and every line outside one is where it does
        // not.
        let mut inside_install = false;
        for directive in directives(dockerfile) {
            if directive.contains("apt-get install") {
                inside_install = true;
            }
            let continues = directive.ends_with('\\');
            let was_inside = inside_install;
            if !continues {
                inside_install = false;
            }
            if was_inside {
                continue;
            }
            for word in directive.split_whitespace() {
                let word = word
                    .trim_end_matches('\\')
                    .trim_matches(['"', '\''])
                    .rsplit('/')
                    .next()
                    .unwrap_or_default();
                let name = word.split('=').next().unwrap_or(word);
                assert!(
                    name != "git" && !name.starts_with("git-"),
                    "{vendor} reaches Git outside the package floor: {directive}"
                );
            }
        }
    }
}

/// AVI-FR-13, AVI-FR-QWVT — the browser of AVI-FR-16: one engine, installed where a
/// foreign UID can reach it. The version is the choice of the Dockerfile's
/// author, so this test does not read it.
///
/// What this cannot assert is that the browser *starts*. That needs a built
/// image and a container runtime, under the launch conditions of EAC-FR-13 and
/// EAC-FR-14 — every capability dropped, no new privileges, and a UID with no
/// account in the image — and it is `verify.sh`'s.
#[test]
fn each_image_carries_one_browser_a_foreign_uid_can_reach() {
    for (vendor, dockerfile) in dockerfiles() {
        assert!(
            npm_packages(dockerfile).iter().any(|p| p == "playwright"),
            "{vendor} does not install the browser runtime"
        );

        // One engine. Each of the others is several hundred megabytes for a
        // capability no check of a view needs.
        assert!(
            dockerfile.contains("playwright install chromium"),
            "{vendor} does not install Chromium"
        );
        for other in ["install firefox", "install webkit", "install --with-deps"] {
            assert!(
                !dockerfile.contains(other),
                "{vendor} installs more than the one engine AVI-FR-16 states: {other}"
            );
        }

        // Reachable by whatever UID the launch supplies: a fixed path outside
        // any home directory, made readable and executable for everyone. The
        // executor runs a container as the host user's UID (EAC-FR-14), which
        // has no account in the image, and the layer that installs the browser
        // runs as root — so a browser left in an installing user's own cache
        // would be invisible to the process that needs it.
        assert!(
            dockerfile.contains("ENV PLAYWRIGHT_BROWSERS_PATH=/opt/ms-playwright"),
            "{vendor} does not name the browser path, so a foreign UID cannot find it"
        );
        assert!(
            dockerfile.contains("chmod -R a+rX /opt/ms-playwright"),
            "{vendor} does not make the browser readable to the UID a launch supplies"
        );
        // And not writable by it: the browser is part of the image.
        //
        // Scoped to the directives that name the browser path rather than
        // searched for across the file, because other paths in this image are
        // deliberately writable by whatever UID a launch supplies — Cargo's
        // caches (AVI-FR-17) and the home directory (AVI-FR-18) — and a
        // whole-file search cannot tell one `chmod` from another.
        for directive in directives(dockerfile)
            .into_iter()
            .filter(|directive| directive.contains("/opt/ms-playwright"))
        {
            assert!(
                !grants_write(directive),
                "{vendor} makes the browser path writable, which AVI-FR-16 does not: {directive}"
            );
            assert!(
                !directive.contains("chown 10001:10001 /opt"),
                "{vendor} gives the browser path away to a user, which AVI-FR-16 does not: {directive}"
            );
        }
    }
}

/// AVI-FR-13, AVI-FR-QWVT — the toolchains of AVI-FR-17: each installed, and the one
/// installer that arrives over the network checked against a recorded digest
/// before it runs. The versions are the choice of the Dockerfile's author, so
/// this test does not read them.
///
/// What this cannot assert is that any of them *builds*. A linker that is
/// missing, and a cache directory the launching UID does not own, both leave a
/// Dockerfile that reads correctly and a toolchain that fails on its first
/// use — so the compile itself is `verify.sh`'s, under the launch conditions
/// of EAC-FR-13 and EAC-FR-14.
#[test]
fn each_image_installs_the_toolchains() {
    for (vendor, dockerfile) in dockerfiles() {
        // Each is installed. The npm packages are read as names of an install
        // block, because the bare word `pnpm` also stands in `PNPM_HOME`.
        let packages = npm_packages(dockerfile);
        for package in ["pnpm", "typescript"] {
            assert!(packages.iter().any(|p| p == package), "{vendor} does not install {package}");
        }
        assert!(
            dockerfile.contains("--default-toolchain"),
            "{vendor} does not install a Rust toolchain"
        );

        // The Rust components the work uses, and no more than those: the
        // toolchain is installed at its minimal profile.
        assert!(
            dockerfile.contains("--profile minimal"),
            "{vendor} installs more of the Rust toolchain than the work uses"
        );
        for component in ["--component rustfmt", "--component clippy"] {
            assert!(dockerfile.contains(component), "{vendor} does not install {component}");
        }

        // The installer is the one part of an image that arrives over the
        // network without a digest of its own. Read as one block, because
        // every claim below is about the order of a shell script rather than
        // about the presence of a line in a file.
        let rustup = run_block(dockerfile, "rustup-init");
        assert!(
            rustup.starts_with("RUN set -eux;"),
            "{vendor} runs the Rust installer in a shell that does not stop on a failed command, so a failed checksum would not stop the build"
        );

        // From the release archive over TLS — not from a mirror, and not over
        // a scheme a checksum cannot save.
        assert!(
            rustup.contains("https://static.rust-lang.org/rustup/archive/"),
            "{vendor} fetches the Rust installer from somewhere other than the release archive"
        );

        // And checked *before* it runs. Every other assertion here is a
        // substring, which a reordering would satisfy while verifying nothing.
        let checked = rustup.find("sha256sum --check --strict").unwrap_or_else(|| {
            panic!("{vendor} runs the Rust installer without checking it against a digest")
        });
        let executed = rustup
            .find("/tmp/rustup-init -y")
            .unwrap_or_else(|| panic!("{vendor} does not run the Rust installer it downloaded"));
        assert!(
            checked < executed,
            "{vendor} runs the Rust installer before checking it, which checks nothing"
        );

        // One checksum per architecture, each a real digest, and no two
        // architectures sharing one.
        let checksums: Vec<&str> =
            rustup.split("sha256='").skip(1).filter_map(|rest| rest.split('\'').next()).collect();
        assert_eq!(
            checksums.len(),
            2,
            "{vendor} records {} Rust installer checksums, not one per architecture",
            checksums.len()
        );
        for checksum in &checksums {
            assert!(
                checksum.len() == 64
                    && checksum.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)),
                "{vendor} records something other than a SHA-256: {checksum}"
            );
        }
        assert_ne!(
            checksums[0], checksums[1],
            "{vendor} records one checksum for two architectures, so one of them is unverified"
        );

        // An architecture with no checksum stops the build rather than
        // falling back to an unverified download.
        assert!(
            rustup.contains("no rustup-init checksum recorded for architecture"),
            "{vendor} does not say why an unknown architecture is refused"
        );
        assert!(
            rustup.contains("exit 1"),
            "{vendor} does not stop on an architecture it has no checksum for"
        );

        // Cargo's directories are writable by whatever UID a launch supplies:
        // Cargo writes its registry index and its package cache on every
        // build, and rustup writes a toolchain there when a repository asks
        // for a version the image does not carry.
        //
        // Asserted as the outcome rather than as a literal command, so a later
        // edit may change the form without failing a test that is about
        // whether the directories can be written.
        assert!(
            grants_write(&rustup)
                && rustup.contains("${RUSTUP_HOME}")
                && rustup.contains("${CARGO_HOME}"),
            "{vendor} leaves the Rust directories unwritable by the UID a launch supplies"
        );
    }
}

/// AVI-FR-17, EAC-FR-14 — the home directory of AVI-FR-18, which the image names rather
/// than leaving to the container runtime.
///
/// A runtime derives a home from the passwd entry of the user it starts, and
/// the UID the executor supplies (EAC-FR-14) has no entry in either image — so
/// an unnamed `$HOME` is `/`, which nothing may write, and the vendor CLI's
/// scratch state, npm's cache, and pnpm's store all fail there.
///
/// What this cannot assert is `$HOME`'s value inside a running container, which
/// needs a runtime and is `verify.sh`'s half of the scenario.
#[test]
fn each_image_names_a_writable_home_for_the_uid_a_launch_supplies() {
    for (vendor, dockerfile) in dockerfiles() {
        let envs = env_assignments(dockerfile);
        for named in ["HOME=/home/agent", "PNPM_HOME=/home/agent/.local/share/pnpm"] {
            assert!(
                envs.iter().any(|assignment| assignment == named),
                "{vendor} does not name {named}, so a foreign UID gets `/` as its home"
            );
        }

        // Cargo's binaries and pnpm's are both in reach without a path in
        // front of them; pnpm refuses a global install when its own bin
        // directory is not on `PATH`.
        let path = envs
            .iter()
            .find(|assignment| assignment.starts_with("PATH="))
            .unwrap_or_else(|| panic!("{vendor} sets no PATH"));
        for directory in ["/usr/local/cargo/bin", "/home/agent/.local/share/pnpm/bin"] {
            assert!(path.contains(directory), "{vendor} leaves {directory} off PATH: {path}");
        }

        // And the home is writable by whatever UID the launch supplies. A
        // container belongs to one agent alone, so this crosses no boundary
        // the launch has not already decided. Asserted as the outcome rather
        // than as a literal command, for the reason the Cargo directories are.
        let home = run_block(dockerfile, "/home/agent");
        assert!(
            grants_write(&home),
            "{vendor} leaves the home directory unwritable by the UID a launch supplies: {home}"
        );
    }
}

/// A release archive that both images fetch by a pinned version and check
/// against one SHA-256 per architecture before they unpack it.
struct CheckedRelease {
    /// The tool, as an assertion message names it.
    tool: &'static str,
    /// The `ARG` line prefix that pins the version.
    version_arg: &'static str,
    /// A part of the download URL that finds the `RUN` block.
    url_marker: &'static str,
    /// The download URL as the block writes it, with the pinned version in it.
    url: &'static str,
    /// The archive path that the block checks and unpacks.
    archive: &'static str,
    /// The message of the block for an architecture with no checksum.
    no_checksum: &'static str,
    /// The `tar` arguments that put the tool on the `PATH`.
    unpack_to: &'static str,
    /// Each architecture of the `case`, with a text its arm must hold.
    arch_arms: [(&'static str, &'static str); 2],
}

fn sha256_values(block: &str) -> Vec<String> {
    block.split("sha256='").skip(1).filter_map(|r| r.split('\'').next()).map(String::from).collect()
}

/// Asserts that both images install `release` the same way: one exact pinned
/// version, a check before the unpack, and one checksum per architecture.
fn assert_checked_release(release: &CheckedRelease) {
    let tool = release.tool;
    let mut versions: Vec<String> = Vec::new();
    let mut blocks: Vec<String> = Vec::new();
    for (vendor, dockerfile) in dockerfiles() {
        let version = directives(dockerfile)
            .into_iter()
            .find_map(|line| line.strip_prefix(release.version_arg))
            .unwrap_or_else(|| panic!("{vendor} does not pin {tool}"));
        assert!(
            version.split('.').count() == 3 && version.split('.').all(|p| p.parse::<u32>().is_ok()),
            "{vendor} pins {tool} to something other than an exact version: {version}"
        );
        versions.push(version.to_string());

        let block = run_block(dockerfile, release.url_marker);
        assert!(block.starts_with("RUN set -eux;"), "{vendor}: a failed check must stop the build");
        let checked = block
            .find("sha256sum --check --strict")
            .unwrap_or_else(|| panic!("{vendor} unpacks {tool} without checking it"));
        let unpacked = block
            .find(&format!("tar -xzf {}", release.archive))
            .unwrap_or_else(|| panic!("{vendor} does not unpack the archive it downloaded"));
        assert!(checked < unpacked, "{vendor} unpacks {tool} before checking it");

        let checksums = sha256_values(&block);
        assert_eq!(checksums.len(), 2, "{vendor} records one checksum per architecture");
        for checksum in &checksums {
            assert!(
                checksum.len() == 64
                    && checksum.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)),
                "{vendor} records something other than a SHA-256: {checksum}"
            );
        }
        assert_ne!(
            checksums[0], checksums[1],
            "{vendor} shares one checksum between two architectures"
        );
        assert!(
            block.contains(release.no_checksum) && block.contains("exit 1"),
            "{vendor} does not stop on an architecture it has no checksum for"
        );
        assert!(block.contains(release.unpack_to), "{vendor} puts {tool} off the PATH");
        assert!(
            block.contains(release.url),
            "{vendor} downloads a release other than the one it pins"
        );
        for (arch, expected) in release.arch_arms {
            let arm = block
                .split_once(&format!("{arch})"))
                .and_then(|(_, rest)| rest.split(";;").next())
                .unwrap_or_else(|| panic!("{vendor} names no case for {arch}"));
            assert_eq!(arm.matches("sha256='").count(), 1, "{vendor}: {arch} has not one checksum");
            assert!(arm.contains(expected), "{vendor}: the {arch} arm lacks {expected}: {arm}");
        }
        blocks.push(block);
    }
    assert_eq!(versions[0], versions[1], "the two images pin different versions of {tool}");
    assert_eq!(
        sha256_values(&blocks[0]),
        sha256_values(&blocks[1]),
        "the two images check different archives of {tool}"
    );
}

/// AVI-FR-NEGK — both images carry the `task` runner at one pinned version,
/// fetched from the release archive and checked against a SHA-256 per
/// architecture before it is unpacked.
#[test]
fn each_image_carries_a_checked_task_runner() {
    assert_checked_release(&CheckedRelease {
        tool: "the task runner",
        version_arg: "ARG TASK_VERSION=",
        url_marker: "go-task/task/releases/download",
        url: "/releases/download/v${TASK_VERSION}/task_linux_${arch}.tar.gz",
        archive: "/tmp/task.tar.gz",
        no_checksum: "no go-task checksum recorded for architecture",
        unpack_to: "-C /usr/local/bin task",
        arch_arms: [("amd64", "sha256='"), ("arm64", "sha256='")],
    });
}

/// AVI-FR-PBVT — both images carry `cargo-nextest` at one pinned version,
/// fetched from the release archive and checked against a SHA-256 per
/// architecture before it is unpacked.
#[test]
fn each_image_carries_a_checked_cargo_nextest() {
    assert_checked_release(&CheckedRelease {
        tool: "cargo-nextest",
        version_arg: "ARG NEXTEST_VERSION=",
        url_marker: "nextest-rs/nextest/releases/download",
        url: "/releases/download/cargo-nextest-${NEXTEST_VERSION}/cargo-nextest-${NEXTEST_VERSION}-${target}.tar.gz",
        archive: "/tmp/cargo-nextest.tar.gz",
        no_checksum: "no cargo-nextest checksum recorded for architecture",
        unpack_to: "-C /usr/local/bin cargo-nextest",
        arch_arms: [
            ("amd64", "target='x86_64-unknown-linux-gnu'"),
            ("arm64", "target='aarch64-unknown-linux-gnu'"),
        ],
    });
}

/// AVI-FR-WWVY — the Claude Code image sets both Bash timeouts to 15 minutes,
/// and the Codex image, whose CLI reads neither, sets none.
#[test]
fn the_claude_code_image_sets_the_bash_timeouts() {
    for (vendor, dockerfile) in dockerfiles() {
        let assignments = env_assignments(dockerfile);
        for name in ["BASH_DEFAULT_TIMEOUT_MS", "BASH_MAX_TIMEOUT_MS"] {
            let set = assignments.iter().any(|a| a == &format!("{name}=900000"));
            if vendor == "claude-code" {
                assert!(set, "{vendor} does not set {name}=900000: {assignments:?}");
            } else {
                assert!(!assignments.iter().any(|a| a.starts_with(name)), "{vendor} sets {name}");
            }
        }
    }
}

/// AVI-FR-RZFR, AVI-FR-NFNR — both images install the OpenSpec CLI at one exact
/// version, and both turn its telemetry off.
#[test]
fn each_image_carries_the_openspec_cli_with_its_telemetry_off() {
    let mut pins = Vec::new();
    for (vendor, dockerfile) in dockerfiles() {
        let packages = npm_packages(dockerfile);
        assert!(
            packages.iter().any(|p| p == "@fission-ai/openspec"),
            "{vendor} does not install the OpenSpec CLI: {packages:?}"
        );
        let pin = dockerfile
            .lines()
            .find_map(|line| line.trim().strip_prefix("ARG OPENSPEC_VERSION="))
            .unwrap_or_else(|| panic!("{vendor} does not pin the OpenSpec CLI"));
        assert!(
            pin.split('.').count() == 3 && pin.split('.').all(|n| n.parse::<u64>().is_ok()),
            "{vendor} pins the OpenSpec CLI to {pin:?}, not an exact version"
        );
        pins.push(pin.to_string());
        let assignments = env_assignments(dockerfile);
        assert!(
            assignments.iter().any(|a| a == "OPENSPEC_TELEMETRY=0"),
            "{vendor} does not set OPENSPEC_TELEMETRY=0: {assignments:?}"
        );
    }
    assert_eq!(pins[0], pins[1], "the two images pin different OpenSpec CLI versions");
    assert!(README.contains("ARG OPENSPEC_VERSION"), "the README does not name the OpenSpec pin");
    assert!(README.contains(&pins[0]), "the README does not name the pinned version {}", pins[0]);
}

/// The Cargo configuration that the `printf '%s\n'` of the mold `RUN` writes,
/// rebuilt from its arguments, one line for each argument.
fn written_cargo_config(dockerfile: &str) -> String {
    let lines: Vec<&str> = dockerfile.lines().map(str::trim).collect();
    let start = lines
        .iter()
        .position(|line| line.starts_with(r"printf '%s\n' \"))
        .expect("no printf writes the Cargo configuration");
    let end = lines[start..]
        .iter()
        .position(|line| line.starts_with(r#"> "${CARGO_HOME}/config.toml""#))
        .map(|at| start + at)
        .expect("the printf does not write ${CARGO_HOME}/config.toml");
    lines[start + 1..end]
        .iter()
        .map(|line| {
            let argument = line.trim_end_matches('\\').trim();
            argument
                .strip_prefix('\'')
                .and_then(|a| a.strip_suffix('\''))
                .unwrap_or_else(|| panic!("{argument:?} is not one quoted printf argument"))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// AVI-FR-NFFO — Cargo links each Linux target through `mold`. The image sets
/// the `linker` of both Linux targets in `$CARGO_HOME/config.toml` to a wrapper
/// that calls `cc` with every argument and `-fuse-ld=mold` last, so that a
/// `-fuse-ld=lld` from `rustc` cannot replace it, after the Rust toolchain has
/// made `CARGO_HOME`. The file holds nothing but those two `linker` keys: a
/// target's `rustflags` makes Cargo ignore a repository's `build.rustflags`.
///
/// That the built program was linked by `mold` is `verify.sh`'s to show
/// (AVI-FR-MYOU); this reads what the definitions say.
#[test]
fn each_image_links_rust_through_mold() {
    for (vendor, dockerfile) in dockerfiles() {
        let block = run_block(dockerfile, "/usr/local/bin/cc-mold");
        for needle in [
            r#"printf '#!/bin/sh\nexec cc "$@" -fuse-ld=mold\n' > /usr/local/bin/cc-mold;"#,
            "chmod 0755 /usr/local/bin/cc-mold",
            "mold --version",
        ] {
            assert!(
                block.contains(needle),
                "{vendor} does not set up mold with {needle:?}: {block}"
            );
        }

        // The configuration file, parsed: two targets, one key each.
        let config: toml::Value = toml::from_str(&written_cargo_config(dockerfile))
            .unwrap_or_else(|e| panic!("{vendor} writes a malformed Cargo config: {e}"));
        let top: Vec<&String> = config.as_table().unwrap().keys().collect();
        assert_eq!(top, ["target"], "{vendor} writes more than target tables: {config}");
        let targets = config["target"].as_table().unwrap();
        let mut triples: Vec<&String> = targets.keys().collect();
        triples.sort();
        assert_eq!(triples, ["aarch64-unknown-linux-gnu", "x86_64-unknown-linux-gnu"]);
        for (triple, table) in targets {
            let keys: Vec<&String> = table.as_table().unwrap().keys().collect();
            assert_eq!(keys, ["linker"], "{vendor} sets more than the linker of {triple}");
            assert_eq!(table["linker"].as_str(), Some("/usr/local/bin/cc-mold"));
        }

        // Both are written after the toolchain RUN has made CARGO_HOME, and
        // CARGO_HOME is set once, so the file stays where Cargo reads it.
        let toolchain = dockerfile.find("--default-toolchain").expect("no Rust toolchain");
        let wrapper = dockerfile.find("printf '#!/bin/sh").unwrap();
        assert!(toolchain < wrapper, "{vendor} writes the Cargo config before the toolchain");
        let assignments = env_assignments(dockerfile);
        let homes = assignments.iter().filter(|a| a.starts_with("CARGO_HOME=")).count();
        assert_eq!(homes, 1, "{vendor} sets CARGO_HOME {homes} times");

        // No environment variable takes the linker choice or the flags away
        // from the configuration files.
        for assignment in assignments {
            let name = assignment.split('=').next().unwrap_or_default();
            assert!(
                !name.starts_with("CARGO_TARGET_")
                    && !name.starts_with("CARGO_BUILD_")
                    && name != "RUSTFLAGS"
                    && name != "CARGO_ENCODED_RUSTFLAGS",
                "{vendor} sets {name}, which overrides a repository's own linker or flags"
            );
        }
    }
}

/// AVI-FR-WZHS — The repository pins the exact Rust version that both images
/// install, so a turn in a new container downloads no toolchain. rustup reads
/// `1.95` and `1.95.0` as two toolchains, so the text must be the same.
#[test]
fn the_repository_pins_the_rust_version_of_the_images() {
    let pin: toml::Value = toml::from_str(include_str!("../../../../rust-toolchain.toml")).unwrap();
    let channel = pin["toolchain"]["channel"].as_str().unwrap();
    assert_eq!(channel.split('.').count(), 3, "{channel} is not an exact version");
    let components = pin["toolchain"]["components"].as_array().unwrap();
    for (vendor, dockerfile) in dockerfiles() {
        let installed = directives(dockerfile)
            .into_iter()
            .find_map(|line| line.trim().strip_prefix("ARG RUST_VERSION="))
            .unwrap_or_else(|| panic!("{vendor} names no Rust version"));
        assert_eq!(channel, installed.trim(), "{vendor} installs another toolchain");
        let block = run_block(dockerfile, "--default-toolchain");
        assert!(
            block.contains(r#"--default-toolchain "${RUST_VERSION}""#),
            "{vendor} does not install the version it names: {block}"
        );
        for component in components {
            let flag = format!("--component {}", component.as_str().unwrap());
            assert!(block.contains(&flag), "{vendor} does not install with {flag:?}");
        }
    }
}
