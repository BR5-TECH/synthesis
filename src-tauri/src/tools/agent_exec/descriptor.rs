//! The container a launch creates (EAC-FR-10): the named Docker parameters and
//! the container specification.
//!
//! Every Docker parameter is a named constant, and every argument of a CLI
//! comes from its adapter ([`super::cli_agents`]). No call site assembles an
//! argument string of its own, which is what makes the complete generated
//! invocation assertable byte-for-byte by a test (EAC-FR-13, EAC-FR-22).
//!
//! ## Where the pinned identity comes from
//!
//! The image reference, its digest, the installed CLI version, and the
//! container UID/GID are read from `docker/agent-images/manifest.toml`, which
//! `../infra/AVI-agent-vendor-images.md` owns (AVI-FR-07). Nothing here hardcodes
//! any of them, so upgrading a vendor CLI is an edit of its Dockerfile and a
//! rebuild — not an edit to this file.
//!
//! The manifest is `include_str!`'d rather than read at run time: it is
//! application data compiled into the binary, so it cannot be swapped by
//! whoever can write next to the executable, and a malformed manifest fails the
//! build rather than the first launch.

#[cfg(test)]
use std::collections::BTreeMap;
use std::path::Path;
#[cfg(test)]
use std::sync::OnceLock;

#[cfg(test)]
use serde::Deserialize;

mod container;

pub use crate::implementation_agents::activity::{
    milestone_summary, summary_line, ActivityKind, TextFilter, VendorActivity,
    LIMIT_MILESTONE_SUMMARY, LIMIT_SUMMARY_LINE,
};
pub use crate::implementation_agents::call;
pub use container::*;

/// AVI-FR-07: the one record of what each **shipped** image is.
///
/// Compiled in under `cfg(test)` alone, and deliberately so. AVI-FR-07 makes
/// the manifest the record of the shipped pair and names the publish and verify
/// commands as what read it; no launch reads it any more, because the image a
/// container is created from is the one the open project commits (EAC-FR-38).
/// Gating it here is what makes "the repository outside `docker/agent-images/`
/// holds no shipped image reference or digest" (AVI-FR-07) a property of the
/// shipped binary rather than a convention, while the checks that stand in for
/// `verify` still read it.
#[cfg(test)]
const MANIFEST_TOML: &str = include_str!("../../../../docker/agent-images/manifest.toml");

/// AVI-FR-08's "defined but not yet published" value.
///
/// `verify` fails on it by design. A **launch** does not: [`ImageManifestEntry::launch_reference`]
/// addresses such an entry by its tag instead, because a repository digest is
/// something only a registry issues and a locally built image therefore has none
/// however correct it is. What that costs is stated there, and it is the reason
/// the tag an unpublished entry names has to be a tag somebody actually builds.
#[cfg(test)]
pub const UNPUBLISHED_DIGEST: &str =
    "sha256:0000000000000000000000000000000000000000000000000000000000000000";

#[cfg(test)]
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct ImageManifestEntry {
    pub image_ref: String,
    pub image_digest: String,
    pub cli_version: String,
    pub uid: u32,
    pub gid: u32,
}

#[cfg(test)]
impl ImageManifestEntry {
    /// The image as the shipped-image checks address it.
    ///
    /// A **published** image is addressed by the repository without its tag,
    /// pinned by digest (AVI-FR-08): a tag that has moved since publication
    /// cannot resolve to a different image through this, which is the whole
    /// protection the digest buys.
    ///
    /// An image carrying the unpublished sentinel is addressed by its `image_ref`
    /// instead — tag and all. There is no digest to pin to, and a repository
    /// digest is something only a registry issues, so a locally built image has
    /// none however correct it is. `verify` fails on such an entry by design
    /// (AVI-FR-08); nothing launches from here at all.
    pub fn launch_reference(&self) -> String {
        if !self.is_published() {
            return self.image_ref.clone();
        }
        let repository =
            self.image_ref.rsplit_once(':').map_or(self.image_ref.as_str(), |(repo, _)| repo);
        format!("{repository}@{}", self.image_digest)
    }

    pub fn is_published(&self) -> bool {
        self.image_digest != UNPUBLISHED_DIGEST
    }
}

#[cfg(test)]
fn manifest() -> &'static BTreeMap<String, ImageManifestEntry> {
    static PARSED: OnceLock<BTreeMap<String, ImageManifestEntry>> = OnceLock::new();
    PARSED.get_or_init(|| {
        toml::from_str(MANIFEST_TOML).expect("docker/agent-images/manifest.toml is malformed")
    })
}

#[cfg(test)]
pub fn manifest_entry(vendor: &str) -> Option<&'static ImageManifestEntry> {
    manifest().get(vendor)
}

// ---------------------------------------------------------------------------
// Docker parameters (EAC-FR-13)
// ---------------------------------------------------------------------------

/// The host program the runtime seam invokes in production.
pub const DOCKER_PROGRAM: &str = "docker";

/// EAC-FR-37: where the runtime is looked for when `PATH` does not hold it.
///
/// An application bundle started the way a user starts an application inherits
/// the session launcher's `PATH` rather than the one their shell builds — on
/// macOS that is `/usr/bin:/bin:/usr/sbin:/sbin`, which holds no directory a
/// container runtime installs into. A `PATH` lookup by itself therefore reports
/// no runtime on a machine whose runtime is installed and running, and the
/// author is told to install what they already have.
///
/// `$HOME` in an entry is the one the process was given; an entry that needs a
/// home and has none is passed over.
pub const DOCKER_SEARCH_PATHS: &[&str] = &[
    // Docker Desktop's own symlink, and where most Linux packages land.
    "/usr/local/bin/docker",
    // Homebrew on Apple silicon.
    "/opt/homebrew/bin/docker",
    // Docker Desktop's per-user CLI, which recent versions prefer.
    "$HOME/.docker/bin/docker",
    // Rancher Desktop, which supplies a Docker-compatible CLI of its own.
    "$HOME/.rd/bin/docker",
    // The application bundle, where nothing else has been linked.
    "/Applications/Docker.app/Contents/Resources/bin/docker",
];

/// EAC-FR-37: [`DOCKER_SEARCH_PATHS`] with `$HOME` resolved, in order.
///
/// Resolved here rather than at each use so the seam that tries them and the
/// record that names them cannot disagree about what was looked at.
pub fn docker_search_paths() -> Vec<String> {
    let home = std::env::var("HOME").ok();
    DOCKER_SEARCH_PATHS
        .iter()
        .filter_map(|entry| match entry.strip_prefix("$HOME/") {
            Some(rest) => home.as_ref().map(|home| format!("{home}/{rest}")),
            None => Some((*entry).to_string()),
        })
        .collect()
}
/// EAC-FR-ZKMR: where the execution directory is mounted, and the container's
/// working directory, in the **fallback shape** — the shape an execution takes
/// where its own host path is not one a container can be given.
pub const WORKSPACE_TARGET: &str = "/workspace";

/// EAC-FR-ZKMR: a host path a container can be given, or `None` where it cannot.
///
/// Where it can, the container names the path its host names, and what the
/// application calls a file and what the turn inside the container calls it are
/// one string. Two host paths cannot be container paths, and each is a fallback
/// rather than a refusal: one that is not absolute in the form the runtime takes
/// — a Windows path names a drive, and a container has no drive to name — and
/// one holding a comma, which the mount syntax separates its own fields with.
pub fn container_path(path: &Path) -> Option<String> {
    let text = path.to_str()?;
    if !text.starts_with('/') || text.contains(',') {
        return None;
    }
    Some(text.to_string())
}
/// The container's network. Named rather than defaulted: both vendor CLIs reach
/// their own services, so `none` would break every launch — but the value is a
/// decision worth reading in a diff rather than an omission.
pub const NETWORK: &str = "bridge";
/// EAC-FR-13: the least privileges the pinned CLIs work under. `--cap-drop ALL`
/// because a Node process editing files in a bind mount needs no Linux
/// capability at all, and `no-new-privileges` because nothing in either image is
/// setuid. Never `--privileged`.
pub const SECURITY_OPTS: &[&str] = &["--cap-drop", "ALL", "--security-opt", "no-new-privileges"];
/// EAC-FR-DKRS: where a container sees the host Docker socket, whatever its
/// host path is.
pub const DOCKER_SOCKET_TARGET: &str = "/var/run/docker.sock";
/// EAC-FR-GKSW: the network of the helper container that reads the socket
/// group. It reads a file and needs no network.
pub const HELPER_NETWORK: &str = "none";
/// EAC-FR-GKSW: the program the helper runs in place of the image entrypoint.
pub const SOCKET_GROUP_ENTRYPOINT: &str = "stat";
/// EAC-FR-GKSW: the arguments of [`SOCKET_GROUP_ENTRYPOINT`]: print the numeric
/// group of the socket at its container path.
pub const SOCKET_GROUP_ARGS: [&str; 3] = ["-c", "%g", DOCKER_SOCKET_TARGET];
/// EAC-FR-DKRS: the host mapping of the host gateway toggle.
pub const DOCKER_HOST_GATEWAY_MAPPING: &str = "host.docker.internal:host-gateway";
/// EAC-FR-DKRS: the variable Testcontainers reads to reach the host, set where
/// the host gateway toggle is on.
pub const TESTCONTAINERS_HOST_OVERRIDE_ENV: &str = "TESTCONTAINERS_HOST_OVERRIDE";
/// EAC-FR-DKRS: the value of [`TESTCONTAINERS_HOST_OVERRIDE_ENV`].
pub const TESTCONTAINERS_HOST_OVERRIDE_VALUE: &str = "host.docker.internal";
/// EAC-FR-QMRW: the variable the sandbox process reaches the Docker daemon of
/// its VM through.
pub const DOCKER_HOST_ENV: &str = "DOCKER_HOST";
/// EAC-FR-QMRW: the value of [`DOCKER_HOST_ENV`], the guest socket of the
/// daemon in the VM.
pub const VM_DOCKER_HOST_VALUE: &str = "unix:///var/run/docker.sock";
