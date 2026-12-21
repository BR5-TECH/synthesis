//! The build folders of a launch, each on a Docker volume (EAC-FR-BRBW,
//! EAC-FR-HYHG, EAC-FR-VQMC, EAC-FR-HVVJ, EAC-FR-WVBY, EAC-FR-JILL,
//! EAC-FR-XIPO).
//!
//! A build reads and writes many small files, and a mount of a host directory
//! is slow for them. The author names the folders in the project's committed
//! settings (PSS-FR-FYLN). Nothing here reads a value from a task, an
//! instruction, or an agent answer.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use super::descriptor::{self, ContainerSpec, VolumeMount, HELPER_NETWORK};
use super::runtime::{
    BuildVolume, CancellationToken, DockerRuntime, RunEnd, RunRequest, RuntimeError, RuntimeOutcome,
};
use super::TurnKind;
use crate::fs::{EntryKind, FsAccess, FsError};
use crate::log_fields;
use crate::logging::{self, Domain, LogSink, BUFFER};

/// EAC-FR-HYHG: what the name of each volume starts with.
const NAME_PREFIX: &str = "synthesis-build-";
/// EAC-FR-HVVJ: the bound of the helper container.
const HELPER_TIMEOUT: Duration = Duration::from_secs(30);
/// EAC-FR-HVVJ: the helper prints one short line for each volume.
const HELPER_OUTPUT_LIMIT: usize = 64 * 1024;

const DOMAINS: &[Domain] = &[Domain::Ai, Domain::Backend];

/// EAC-FR-BRBW: whether a turn of `kind` uses the build folders. Each of these
/// turns works in the working copy itself. A review judges a checkout that is
/// thrown away, and runs no check.
pub(super) fn uses_build_folders(kind: TurnKind) -> bool {
    matches!(kind, TurnKind::Work | TurnKind::MergeWork | TurnKind::Proof)
}

/// EAC-FR-HYHG: the volume of `folder` in the execution directory `checkout`.
pub(super) fn volume_name(checkout: &str, folder: &str) -> String {
    // A line break is in neither path: a mount source and a stored folder
    // cannot hold one, so two pairs never make one text.
    let digest = crate::fs::sha256_bytes(format!("{checkout}\n{folder}").as_bytes());
    let hex = digest.rsplit(':').next().unwrap_or(&digest);
    format!("{NAME_PREFIX}{}", &hex[..hex.len().min(32)])
}

/// EAC-FR-VQMC: why a folder is not mounted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LeftOut {
    NoRepository,
    NotIgnored,
    HoldsTrackedFiles,
    NotAFolder,
    CannotBeCreated,
}

impl LeftOut {
    fn as_str(self) -> &'static str {
        match self {
            LeftOut::NoRepository => "no_repository",
            LeftOut::NotIgnored => "not_ignored",
            LeftOut::HoldsTrackedFiles => "holds_tracked_files",
            LeftOut::NotAFolder => "not_a_folder",
            LeftOut::CannotBeCreated => "cannot_be_created",
        }
    }
}

/// EAC-FR-VQMC: whether `folder` can stand on a volume, with the folder made on
/// the host where it is absent.
fn check_folder(
    fs: &FsAccess,
    checkout: &Path,
    repo: &git2::Repository,
    index: &git2::Index,
    folder: &str,
) -> Result<(), LeftOut> {
    // The slash says that the path is a directory, which a rule such as
    // `target/` needs.
    if !repo.is_path_ignored(Path::new(&format!("{folder}/"))).unwrap_or(false) {
        return Err(LeftOut::NotIgnored);
    }
    let tracked = index.iter().any(|entry| {
        std::str::from_utf8(&entry.path)
            .is_ok_and(|path| crate::project_settings::build_folders::lies_in(path, folder))
    });
    if tracked {
        return Err(LeftOut::HoldsTrackedFiles);
    }
    let mut path = checkout.to_path_buf();
    for segment in folder.split('/') {
        path.push(segment);
        match fs.file_info(&path) {
            Ok(info) if info.kind == EntryKind::Dir => {}
            Ok(_) => return Err(LeftOut::NotAFolder),
            Err(FsError::NotFound { .. }) => break,
            Err(_) => return Err(LeftOut::NotAFolder),
        }
    }
    match fs.create_dir(checkout.join(folder)) {
        Ok(()) | Err(FsError::AlreadyExists { .. }) => Ok(()),
        Err(_) => Err(LeftOut::CannotBeCreated),
    }
}

/// EAC-FR-VQMC: the folders of `configured` that this launch mounts.
fn mountable<S>(sink: &S, fs: &FsAccess, checkout: &Path, configured: &[String]) -> Vec<String>
where
    S: LogSink + Clone + Send + Sync + 'static,
{
    let left_out = |folder: &str, reason: LeftOut| {
        logging::log_warn(
            sink,
            &BUFFER,
            DOMAINS,
            "agent build folder stays on the host",
            log_fields! { "folder" => folder, "reason" => reason.as_str() },
        );
    };
    let opened =
        git2::Repository::open(checkout).and_then(|repo| repo.index().map(|index| (repo, index)));
    let Ok((repo, index)) = opened else {
        configured.iter().for_each(|folder| left_out(folder, LeftOut::NoRepository));
        return Vec::new();
    };
    configured
        .iter()
        .filter(|folder| match check_folder(fs, checkout, &repo, &index, folder) {
            Ok(()) => true,
            Err(reason) => {
                left_out(folder, reason);
                false
            }
        })
        .cloned()
        .collect()
}

/// EAC-FR-HVVJ: the helper container that makes the root of each volume
/// writable. User 0 owns the root of a volume, so it can change the mode with
/// no capability.
pub(super) fn helper_spec(image: &str, volumes: &[VolumeMount]) -> ContainerSpec {
    let mut args = vec!["-v".to_string(), "0777".to_string()];
    let mounts: Vec<VolumeMount> = volumes
        .iter()
        .enumerate()
        .map(|(at, volume)| VolumeMount {
            name: volume.name.clone(),
            target: format!("/synthesis-build/{at}"),
        })
        .collect();
    args.extend(mounts.iter().map(|mount| mount.target.clone()));
    ContainerSpec {
        name: descriptor::unique_container_name(),
        image: image.to_string(),
        host_uid: 0,
        host_gid: 0,
        workdir: "/".to_string(),
        mounts: Vec::new(),
        volumes: mounts,
        groups: Vec::new(),
        extra_hosts: Vec::new(),
        env_names: Vec::new(),
        env_literals: Vec::new(),
        vendor_args: args,
        entrypoint: Some("chmod".to_string()),
        network: HELPER_NETWORK,
    }
}

/// EAC-FR-HVVJ: whether the helper changed the mode of all `volumes`.
fn helper_answer(outcome: &RuntimeOutcome, volumes: usize) -> Result<(), String> {
    let said = String::from_utf8_lossy(&outcome.stderr.bytes);
    let said: String = said.trim().chars().take(200).collect();
    match (outcome.end, outcome.exit_code) {
        (RunEnd::Exited, Some(0)) => Ok(()),
        // The Engine backend can remove a container that ends at once before
        // its exit code is read, and then reports `Terminated` with no code.
        // One line for each volume and no error is the answer of a success.
        (RunEnd::Terminated, None)
            if said.is_empty()
                && outcome
                    .stdout
                    .bytes
                    .split(|b| *b == b'\n')
                    .filter(|l| !l.is_empty())
                    .count()
                    == volumes =>
        {
            Ok(())
        }
        (end, code) => Err(format!("the helper container ended as {end:?} with {code:?}: {said}")),
    }
}

async fn make_writable<S>(
    sink: &S,
    runtime: &dyn DockerRuntime,
    image: &str,
    volumes: &[VolumeMount],
    cancel: CancellationToken,
) -> Result<(), String>
where
    S: LogSink + Clone + Send + Sync + 'static,
{
    let spec = helper_spec(image, volumes);
    let argv = spec.docker_run_args();
    let env = BTreeMap::new();
    let outcome = runtime
        .run(RunRequest {
            argv: &argv,
            container: Some(&spec),
            env: &env,
            stdin: &[],
            timeout: HELPER_TIMEOUT,
            cancel,
            stdout_limit: HELPER_OUTPUT_LIMIT,
            stderr_limit: HELPER_OUTPUT_LIMIT,
            observer: None,
            final_event: None,
        })
        .await;
    let answer = match outcome {
        Ok(outcome) => helper_answer(&outcome, volumes.len()),
        Err(error) => Err(format!("the helper container did not run: {error:?}")),
    };
    // EAC-FR-26: a helper that did not end cleanly is removed, also where the
    // runtime created it and then failed to start it.
    if answer.is_err() && !super::launch_outcome::remove_confirmed(sink, runtime, &spec.name).await
    {
        logging::log_error(
            sink,
            &BUFFER,
            DOMAINS,
            "build folder helper container could not be removed",
            log_fields! { "container" => spec.name.as_str() },
        );
    }
    answer
}

/// EAC-FR-WVBY: remove each volume whose execution directory is gone.
async fn remove_abandoned<S>(sink: &S, runtime: &dyn DockerRuntime, held: &[BuildVolume])
where
    S: LogSink + Clone + Send + Sync + 'static,
{
    for volume in held {
        // A volume with no usable label is not one this module can judge.
        if !volume.name.starts_with(NAME_PREFIX)
            || !Path::new(&volume.checkout).is_absolute()
            || crate::fs::probe_exists(Path::new(&volume.checkout))
        {
            continue;
        }
        match runtime.remove_build_volume(&volume.name).await {
            Ok(()) => logging::log_info(
                sink,
                &BUFFER,
                DOMAINS,
                "build folder volume of a removed working copy was removed",
                log_fields! { "volume" => volume.name.as_str() },
            ),
            Err(error) => logging::log_debug(
                sink,
                &BUFFER,
                DOMAINS,
                "build folder volume of a removed working copy was not removed",
                log_fields! { "volume" => volume.name.as_str(), "error" => format!("{error:?}") },
            ),
        }
    }
}

/// What a launch gives the build folders.
pub(super) struct BuildFolderLaunch<'a> {
    pub fs: &'a FsAccess,
    pub image: &'a str,
    /// The canonical execution directory.
    pub checkout: &'a Path,
    /// EAC-FR-ZKMR: where the execution directory stands in the container.
    pub workspace: &'a str,
    /// PSS-FR-FYLN: the folders the project names.
    pub folders: &'a [String],
    pub cancel: CancellationToken,
}

/// EAC-FR-BRBW: the volumes of one launch, ready for the agent to write.
///
/// EAC-FR-JILL: a failure gives none, and the launch goes on with the folders
/// of the host.
pub(super) async fn volumes_for<S>(
    sink: &S,
    runtime: &dyn DockerRuntime,
    launch: BuildFolderLaunch<'_>,
) -> Vec<VolumeMount>
where
    S: LogSink + Clone + Send + Sync + 'static,
{
    if launch.folders.is_empty() {
        return Vec::new();
    }
    match prepare(sink, runtime, &launch).await {
        Ok(volumes) => {
            if !volumes.is_empty() {
                logging::log_info(
                    sink,
                    &BUFFER,
                    DOMAINS,
                    "agent build folders are on Docker volumes",
                    log_fields! { "volumes" => volumes.len() },
                );
            }
            volumes
        }
        Err(cause) => {
            logging::log_warn(
                sink,
                &BUFFER,
                DOMAINS,
                "agent build folders stay on the host because a volume is not usable",
                log_fields! { "cause" => cause },
            );
            Vec::new()
        }
    }
}

async fn prepare<S>(
    sink: &S,
    runtime: &dyn DockerRuntime,
    launch: &BuildFolderLaunch<'_>,
) -> Result<Vec<VolumeMount>, String>
where
    S: LogSink + Clone + Send + Sync + 'static,
{
    let failed = |what: &str, error: RuntimeError| format!("{what}: {error:?}");
    let held = runtime.build_volumes().await.map_err(|e| failed("list", e))?;
    remove_abandoned(sink, runtime, &held).await;
    let folders = mountable(sink, launch.fs, launch.checkout, launch.folders);
    if folders.is_empty() {
        return Ok(Vec::new());
    }
    let checkout = launch.checkout.to_string_lossy().into_owned();
    let volumes = mounts_of(&checkout, launch.workspace, &folders);
    for volume in &volumes {
        if held.iter().any(|held| held.name == volume.name) {
            continue;
        }
        let wanted = BuildVolume { name: volume.name.clone(), checkout: checkout.clone() };
        runtime.create_build_volume(&wanted).await.map_err(|e| failed("create", e))?;
    }
    // At every launch and not only for a new volume: an application that ends
    // between the create and the helper leaves a volume no agent can write.
    make_writable(sink, runtime, launch.image, &volumes, launch.cancel.clone()).await?;
    Ok(volumes)
}

fn mounts_of(checkout: &str, workspace: &str, folders: &[String]) -> Vec<VolumeMount> {
    folders
        .iter()
        .map(|folder| VolumeMount {
            name: volume_name(checkout, folder),
            target: format!("{workspace}/{folder}"),
        })
        .collect()
}

/// EAC-FR-XIPO: the volumes that exist for `checkout`, for an interactive
/// launch. It creates and removes none, and a runtime that does not answer
/// gives none.
pub(super) async fn existing_volumes(
    runtime: &dyn DockerRuntime,
    checkout: &Path,
    workspace: &str,
    folders: &[String],
) -> Vec<VolumeMount> {
    if folders.is_empty() {
        return Vec::new();
    }
    let held = match runtime.build_volumes().await {
        Ok(held) => held,
        Err(error) => {
            logging::log_warn(
                &logging::Unpublished,
                &BUFFER,
                DOMAINS,
                "interactive launch could not read the build folder volumes",
                log_fields! { "error" => format!("{error:?}") },
            );
            return Vec::new();
        }
    };
    mounts_of(&checkout.to_string_lossy(), workspace, folders)
        .into_iter()
        .filter(|volume| held.iter().any(|held| held.name == volume.name))
        .collect()
}

/// EAC-FR-BRBW: a sandbox and a dev container do not use the build folders, and
/// the record says so.
pub(super) fn note_unused<S>(sink: &S, folders: &[String])
where
    S: LogSink + Clone + Send + Sync + 'static,
{
    if folders.is_empty() {
        return;
    }
    logging::log_info(
        sink,
        &BUFFER,
        DOMAINS,
        "agent build folders are not used outside a Docker container",
        log_fields! { "folders" => folders.len() },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::agent_exec::runtime::CapturedStream;

    fn outcome(end: RunEnd, exit_code: Option<i32>, stdout: &str, stderr: &str) -> RuntimeOutcome {
        let stream = |text: &str| CapturedStream { bytes: text.into(), truncated: false };
        RuntimeOutcome {
            stop_unconfirmed: false,
            end,
            exit_code,
            stdout: stream(stdout),
            stderr: stream(stderr),
        }
    }

    // EAC-FR-HVVJ: the helper succeeds with exit code 0, or where the Engine
    // removed the container before its code was read and one line for each
    // volume says that the mode was set.
    #[test]
    fn the_answer_of_the_helper_is_read_from_its_code_or_its_lines() {
        let two = "mode of '/a' changed\nmode of '/b' retained\n";
        let ok = |end, code, out, err| helper_answer(&outcome(end, code, out, err), 2).is_ok();
        assert!(ok(RunEnd::Exited, Some(0), "", ""));
        assert!(ok(RunEnd::Terminated, None, two, ""));
        assert!(!ok(RunEnd::Exited, Some(1), two, ""));
        assert!(!ok(RunEnd::Terminated, None, two, "chmod: not permitted"));
        assert!(!ok(RunEnd::Terminated, None, "mode of '/a' changed\n", ""));
        assert!(!ok(RunEnd::TimedOut, None, two, ""));
        assert!(!ok(RunEnd::Cancelled, None, two, ""));
    }
}
