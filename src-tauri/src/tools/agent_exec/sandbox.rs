//! The sandbox runtime (EAC-FR-SNMS through EAC-FR-VPNW).
//!
//! Where the author's isolation is Microsandbox and a launch belongs to a
//! graduation run, the agent runs as a process inside a micro VM that the run's
//! queue shares. This module holds what is the same under test and in a
//! shipped build: the seam a VM is reached through ([`SandboxRuntime`]), the
//! one-VM-per-scope pool with its reuse rule (EAC-FR-DWBS, EAC-FR-UEFI), and the
//! image sourcing with its export fallback (EAC-FR-QULL, EAC-FR-ASNS,
//! EAC-FR-IGBY). The production binding of the seam is `micro`, compiled for
//! Linux and macOS alone (EAC-FR-HMBJ).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::runtime::{
    BoxFuture, CancellationToken, RunEnd, RuntimeError, RuntimeOutcome, StreamObserver,
};
use super::TurnKind;
use crate::agentic::SecretString;
use crate::fs::FsAccess;
use crate::isolation::{AllowedHost, SandboxSettings};
use crate::log_fields;
use crate::logging::{self, Domain, LogSink, BUFFER};

pub mod images;
// Compiled under test too, because the real-runtime probe of EAC-FR-RVQE binds
// it. A test build still uses `NoSandbox` as its production runtime.
mod catalog;
// EAC-FR-NDDZ: the catalog guard, which only macOS needs.
#[cfg(target_os = "macos")]
pub mod catalog_guard;
pub use catalog::{GuardEnd, GuardOutcome, GuardReport};
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod daemon;
mod failure;
#[cfg(test)]
pub mod fake_stdio;
pub mod gateway;
mod interactive_attach;
pub use interactive_attach::{InteractiveVmProcess, NO_VM_RUNNING};
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub mod micro;
pub use failure::{SandboxFailure, SandboxFailureCause};
mod network;
mod pool;
mod stdio;
mod stops;

pub use stdio::{
    HeldStdio, HeldVm, SandboxStdio, SandboxStdioProcess, StdioPipes, STDIO_KILL_GRACE,
};
pub use stops::*;

/// The domains every record of this module carries (EAC-FR-FUNB).
const DOMAINS: [Domain; 2] = [Domain::Ai, Domain::Backend];

/// EAC-FR-IGBY: the subdirectory of `app_data_dir()` exports are kept in.
pub const EXPORT_CACHE_DIRNAME: &str = "sandbox-images";

/// EAC-FR-MNEH: the bound on one boot, from its first pull to a running VM.
/// Longer than the bound of one export (`runtime::export::EXPORT_TIMEOUT`).
pub const BOOT_BOUND: Duration = Duration::from_secs(45 * 60);
const _: () = assert!(BOOT_BOUND.as_secs() > super::runtime::export::EXPORT_TIMEOUT.as_secs());

/// EAC-FR-MIQG: how often a wait for the VM or a boot looks at the
/// cancellation token.
const CANCEL_POLL: Duration = Duration::from_millis(50);

// ---------------------------------------------------------------------------
// The shapes (EAC contract surface, "The sandbox runtime")
// ---------------------------------------------------------------------------

/// EAC-FR-SNMS: the run queue whose VM a sandbox launch shares.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SandboxScope {
    /// A stream id, or `worktree:<path>` for a direct run outside a stream.
    pub queue_key: String,
}

/// One directory a VM mounts (EAC-FR-BJLI).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SandboxMount {
    pub source: String,
    pub target: String,
    pub read_only: bool,
}

/// What a VM's egress is (EAC-FR-CGCE, EAC-FR-DMYB).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SandboxNetwork {
    pub block_local_network: bool,
    /// Sorted and without repeats.
    pub allowed: Vec<AllowedHost>,
    /// EAC-FR-BZPC: the gateway addresses that are not public, each allowed by
    /// an address rule. Sorted, without repeats, and empty with the block
    /// switch off. Compared by EAC-FR-LYGN rather than by equality.
    pub gateway_addresses: Vec<std::net::IpAddr>,
    /// EAC-FR-RIUD: the port of the agent MCP endpoint on this machine, allowed
    /// through the sandbox gateway. `None` where the launch attaches no served
    /// tools.
    pub served_port: Option<u16>,
}

/// Everything a VM boots with (EAC-FR-UEFI). Two launches whose specs are
/// equal can share one VM; any difference boots a new one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SandboxSpec {
    /// The project's configured reference (EAC-FR-38).
    pub image: String,
    /// EAC-FR-KTWO: `<uid>:<gid>`, the host user's. Every mount shows the real
    /// host owner, and the process runs as this user.
    pub owner: String,
    pub cpus: u32,
    pub memory_gib: u32,
    /// EAC-FR-QDVN: the root disk, and the write cap of each writable mount.
    pub disk_gib: u32,
    /// Sorted, so an order of composition does not count as a difference.
    pub mounts: Vec<SandboxMount>,
    pub network: SandboxNetwork,
    /// EAC-FR-QMRW: the VM runs a Docker daemon of its own.
    pub docker_daemon: bool,
}

impl SandboxSpec {
    pub fn new(
        image: String,
        owner: String,
        settings: &SandboxSettings,
        mut mounts: Vec<SandboxMount>,
    ) -> SandboxSpec {
        mounts.sort();
        mounts.dedup();
        SandboxSpec {
            image,
            owner,
            cpus: settings.cpus,
            memory_gib: settings.memory_gib,
            disk_gib: settings.disk_gib,
            mounts,
            network: SandboxNetwork {
                block_local_network: settings.block_local_network,
                allowed: settings.allowed.clone(),
                gateway_addresses: Vec::new(),
                served_port: None,
            },
            docker_daemon: false,
        }
    }
}

/// Which image a boot uses (EAC-FR-QULL, EAC-FR-ASNS).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BootImage {
    /// The configured reference, pulled through a registry where the sandbox
    /// runtime does not hold it.
    Registry(String),
    /// A loaded export, under the reference [`images::export_reference`]
    /// derives from its image ID. Never pulled.
    Loaded(String),
}

/// Why a boot failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BootError {
    /// The image could not be found or fetched. The export fallback applies.
    ImageNotFound(String),
    /// EAC-FR-SQWO: the sandbox runtime could not read its own catalog.
    Catalog(String),
    /// Any other failure, with the cause it names (EAC-FR-NCSA).
    Failed(SandboxFailureCause, String),
}

/// One process in a VM (EAC-FR-ZIYG).
pub struct SandboxProcess<'a> {
    /// The vendor's own argument vector. The image's entrypoint runs it.
    pub vendor_args: &'a [String],
    pub workdir: &'a str,
    /// `<uid>:<gid>`, the host user's.
    pub user: String,
    /// Every variable, with its value, on this process alone.
    pub env: Vec<(String, SecretString)>,
    pub stdin: &'a [u8],
    pub timeout: Duration,
    pub cancel: CancellationToken,
    pub stdout_limit: usize,
    pub stderr_limit: usize,
    pub observer: Option<&'a dyn StreamObserver>,
    /// EAC-FR-HZIE: the vendor's final event and its grace.
    pub final_event: Option<super::final_event::FinalEventRule>,
    /// EAC-FR-33: told of a runtime event that changes nothing in the run, so
    /// it reaches the log rather than being dropped. It is given a short
    /// description, never output of the process.
    pub unread_event: Option<&'a (dyn Fn(&str) + Send + Sync)>,
}

/// EAC-FR-PWLA: the environment of a sandbox process. The image's `Env` comes
/// first, and a variable of the launch replaces an image variable of the same
/// name, as `docker run` composes them. An image entry with no `=` names no
/// value and is left out.
pub fn compose_env(
    image_env: &[String],
    process_env: &[(String, SecretString)],
) -> Vec<(String, SecretString)> {
    let mut composed: Vec<(String, SecretString)> = Vec::new();
    for entry in image_env {
        let Some((name, value)) = entry.split_once('=') else {
            continue;
        };
        composed.retain(|(existing, _)| existing != name);
        composed.push((name.to_string(), SecretString::new(value.to_string())));
    }
    for (name, value) in process_env {
        composed.retain(|(existing, _)| existing != name);
        composed.push((name.clone(), SecretString::new(value.expose().to_string())));
    }
    composed
}

/// EAC-FR-VPNW: every VM operation goes through this seam.
pub trait SandboxRuntime: Send + Sync {
    /// Boot `vm` with `spec` from `image`, replacing a VM left under that name.
    fn boot<'a>(
        &'a self,
        vm: &'a str,
        spec: &'a SandboxSpec,
        image: &'a BootImage,
    ) -> BoxFuture<'a, Result<(), BootError>>;

    /// Load an export under `reference`, where the sandbox runtime does not
    /// hold that reference already. A failure is `Catalog` or names its cause.
    fn load_export<'a>(
        &'a self,
        archive: &'a Path,
        reference: &'a str,
    ) -> BoxFuture<'a, Result<(), BootError>>;

    /// EAC-FR-SQWO: open a new connection to the runtime's own catalog, for
    /// every later operation of this process.
    fn reopen_catalog(&self) -> BoxFuture<'_, Result<(), String>>;

    /// Run one process in the running `vm` (EAC-FR-ZIYG).
    fn run<'a>(
        &'a self,
        vm: &'a str,
        process: SandboxProcess<'a>,
    ) -> BoxFuture<'a, Result<RuntimeOutcome, RuntimeError>>;

    /// EAC-FR-JRVY: drop the guest's file caches of the running `vm`, so the
    /// next process sees every change the host made to a mount.
    fn refresh<'a>(&'a self, vm: &'a str) -> BoxFuture<'a, Result<(), String>>;

    /// Stop and remove `vm`. A VM that is not there is not an error.
    fn stop<'a>(&'a self, vm: &'a str) -> BoxFuture<'a, ()>;

    /// EAC-FR-QQMA: start one process with a terminal in the running `vm`. It
    /// never boots, and it is refused with [`NO_VM_RUNNING`] where `vm` is not
    /// running.
    fn attach_interactive<'a>(
        &'a self,
        _vm: &'a str,
        _process: InteractiveVmProcess,
    ) -> BoxFuture<'a, Result<crate::terminals::process::ProcessHandle, String>> {
        Box::pin(async { Err(NO_VM_RUNNING.to_string()) })
    }

    /// EAC-FR-WTFH: replace the lines of the guest `/etc/hosts` that the
    /// executor owns with `text`, as root.
    fn pin_hosts<'a>(&'a self, _vm: &'a str, _text: &'a str) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }

    /// EAC-FR-QMRW: start the image's `dockerd` as root in the running `vm`,
    /// with `group` as the group of its socket, and wait until it answers. An
    /// error says why it is not available (EAC-FR-ZPTA).
    fn start_docker_daemon<'a>(
        &'a self,
        vm: &'a str,
        group: u32,
    ) -> BoxFuture<'a, Result<(), String>>;

    /// EAP-FR-KGSE: start one process with piped stdin, stdout, and stderr,
    /// and no terminal, in the running `vm`. It never boots. The process runs
    /// until it ends or its control terminates it. A runtime that cannot start
    /// such a process refuses with `LaunchFailed`.
    fn start_stdio<'a>(
        &'a self,
        _vm: &'a str,
        _process: SandboxStdioProcess,
    ) -> BoxFuture<'a, Result<SandboxStdio, RuntimeError>> {
        Box::pin(async {
            Err(RuntimeError::LaunchFailed(
                "this sandbox runtime cannot start a stdio process".to_string(),
            ))
        })
    }

    /// EAC-FR-NDDZ: keep a catalog guard running beside the catalog
    /// connection. `renew` ends the earlier guard and starts a new one. A
    /// runtime that needs no guard reports `NotNeeded`.
    fn guard_catalog(&self, _renew: bool) -> BoxFuture<'_, GuardReport> {
        Box::pin(async { GuardReport::default() })
    }
}

/// EAC-FR-QULL / EAC-FR-FNMI: why the backend gave no image ID.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImageIdError {
    /// The backend answered: it does not hold the image.
    Absent(String),
    /// The backend did not answer, or its answer could not be read.
    Unavailable(String),
}

impl ImageIdError {
    pub fn message(&self) -> &str {
        match self {
            ImageIdError::Absent(message) | ImageIdError::Unavailable(message) => message,
        }
    }
}

/// EAC-FR-QULL: the verified Docker backend, as the export fallback reads it.
pub trait ImageExporter: Send + Sync {
    /// The image ID (`sha256:<hex>`) the backend holds for `reference`.
    fn image_id<'a>(&'a self, reference: &'a str) -> BoxFuture<'a, Result<String, ImageIdError>>;

    /// Write the `docker save` archive of `reference` to `destination`. The
    /// cache names the image by its ID, so the archive carries no tag
    /// (EAC-FR-ASNS).
    fn export<'a>(
        &'a self,
        reference: &'a str,
        destination: &'a Path,
        fs: &'a FsAccess,
    ) -> BoxFuture<'a, Result<(), String>>;
}

// ---------------------------------------------------------------------------
// The pool (EAC-FR-DWBS, EAC-FR-UEFI)
// ---------------------------------------------------------------------------

/// What a booted VM booted with.
#[derive(Clone)]
struct Booted {
    spec: SandboxSpec,
    /// EAC-FR-HXDN: the device and the inode of each read/write mount source,
    /// in the order of `spec.mounts`.
    identities: Vec<Option<(u64, u64)>>,
    /// The stop epoch it booted in (EAC-FR-ABHG).
    epoch: u64,
    /// EAC-FR-WTFH: the hosts text last written to the VM.
    pins: Option<String>,
}

/// One VM's slot. Held for the whole of a launch, so launches of one scope run
/// one at a time (EAC-FR-DWBS).
type Slot = Arc<tokio::sync::Mutex<Option<Booted>>>;

/// EAC-FR-DWBS: at most one VM per scope, and the record of what it booted
/// with.
pub struct SandboxPool {
    runtime: Arc<dyn SandboxRuntime>,
    slots: Mutex<HashMap<String, Slot>>,
    /// EAC-FR-ABHG: advanced by every stop of all VMs. A VM booted in an
    /// earlier epoch was stopped, also where a launch held its slot then, so
    /// it is never reused.
    epoch: std::sync::atomic::AtomicU64,
    /// EAC-FR-ABHG: the stops of the VMs of one project, by VM name prefix. A
    /// VM sees the sum of this and `epoch`, so a stop of one project makes the
    /// VMs of that project stale and leaves every other project as it is.
    project_epochs: Mutex<HashMap<String, u64>>,
    /// EAC-FR-MNEH: the bound on one boot.
    boot_bound: Duration,
    /// EAC-FR-KWXB: how long a killed stdio process may take to end.
    stdio_kill_grace: Duration,
}

/// What one sandbox launch needs beyond the process.
pub struct SandboxLaunch<'a> {
    pub vm: &'a str,
    pub spec: &'a SandboxSpec,
    /// EAC-FR-HXDN: a `review` or `merge_review` launch never reuses a VM.
    pub turn_kind: TurnKind,
    pub settings: &'a SandboxSettings,
    /// The verified Docker backend, where there is one (EAC-FR-QULL).
    pub exporter: Option<Arc<dyn ImageExporter>>,
    /// EAC-FR-FNMI: the project builds the image from its own Dockerfile.
    pub built_locally: bool,
    pub fs: &'a FsAccess,
    /// EAC-FR-IGBY: where exports are kept.
    pub export_root: PathBuf,
    /// EAC-FR-WTFH: the resolved gateway name the guest pins, if any.
    pub gateway: Option<&'a gateway::GatewayRoute>,
}

/// How a sandbox launch failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SandboxLaunchError {
    /// The VM could not be established (EAC-FR-NCSA).
    Sandbox(SandboxFailure),
    /// The VM is there and the process could not run in it.
    Runtime(RuntimeError),
}

/// Whether a launch can run in the VM its scope has booted.
enum Reuse {
    Yes,
    /// The scope holds no VM.
    Empty,
    /// The scope holds a VM that this launch cannot use, for the reason named.
    No(&'static str),
}

/// EAC-FR-UEFI / EAC-FR-HXDN: a launch reuses the VM only where it booted in
/// this epoch with an equal spec, every read/write source is still the same
/// directory, and the turn is not a review kind. An identity that cannot be
/// read is never the same.
fn reuse(
    booted: Option<&Booted>,
    launch: &SandboxLaunch<'_>,
    identities: &[Option<(u64, u64)>],
    epoch: u64,
) -> Reuse {
    let Some(booted) = booted else {
        return Reuse::Empty;
    };
    if booted.epoch != epoch || !equal_apart_from_gateway(&booted.spec, launch.spec) {
        return Reuse::No("changed_spec");
    }
    // EAC-FR-LYGN: the egress rules are those of the boot, so a VM is reused
    // only where it can reach a wanted gateway address.
    let (had, wants) =
        (&booted.spec.network.gateway_addresses, &launch.spec.network.gateway_addresses);
    let reachable =
        (had.is_empty() && wants.is_empty()) || wants.iter().any(|address| had.contains(address));
    if !reachable {
        return Reuse::No("changed_gateway");
    }
    if matches!(launch.turn_kind, TurnKind::Review | TurnKind::MergeReview) {
        return Reuse::No("fresh_checkout");
    }
    let same = booted.identities.len() == identities.len()
        && booted.identities.iter().zip(identities).all(|(a, b)| a.is_some() && a == b);
    if !same {
        return Reuse::No("changed_directory");
    }
    Reuse::Yes
}

/// EAC-FR-UEFI: two specs that are equal in all but their gateway addresses.
fn equal_apart_from_gateway(a: &SandboxSpec, b: &SandboxSpec) -> bool {
    let mut b = b.clone();
    b.network.gateway_addresses = a.network.gateway_addresses.clone();
    *a == b
}

/// EAC-FR-HXDN: the identity of each read/write mount source, in the order of
/// the spec's mounts.
fn source_identities(spec: &SandboxSpec) -> Vec<Option<(u64, u64)>> {
    spec.mounts
        .iter()
        .filter(|mount| !mount.read_only)
        .map(|mount| crate::fs::probe_directory_identity(Path::new(&mount.source)))
        .collect()
}

/// EAC-FR-MIQG: ends when `cancel` is cancelled, and never before.
pub(super) async fn until_cancelled(cancel: &CancellationToken) {
    while !cancel.is_cancelled() {
        tokio::time::sleep(CANCEL_POLL).await;
    }
}

/// EAC-FR-MIQG: the outcome of a launch cancelled before its process started.
/// It carries no output, so its `response` is null (EAC-FR-25).
pub(super) fn cancelled_outcome() -> RuntimeOutcome {
    RuntimeOutcome {
        stop_unconfirmed: false,
        end: RunEnd::Cancelled,
        exit_code: None,
        stdout: Default::default(),
        stderr: Default::default(),
    }
}

/// EAC-FR-DWBS: the VM name of one scope of one project. A name identifies one
/// queue of one project, and holds nothing that names a path.
pub fn vm_name(project_key: &str, scope: &SandboxScope) -> String {
    let digest = crate::fs::sha256_bytes(scope.queue_key.as_bytes());
    format!("{}{}", vm_prefix(project_key), &digest[..10])
}

/// EAC-FR-ABHG: what the name of every VM of one project starts with, so a
/// project can stop its own VMs and no other.
pub fn vm_prefix(project_key: &str) -> String {
    let digest = crate::fs::sha256_bytes(project_key.as_bytes());
    format!("synthesis-{}-", &digest[..9])
}

/// The part of a VM name that names its project, with the closing dash.
fn project_part(vm: &str) -> &str {
    vm.rfind('-').map_or(vm, |dash| &vm[..=dash])
}

mod production;
pub use production::production_pool;

#[cfg(test)]
mod tests;
