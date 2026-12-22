//! EAC-FR-BRBW, EAC-FR-HYHG, EAC-FR-VQMC, EAC-FR-HVVJ, EAC-FR-WVBY,
//! EAC-FR-JILL, EAC-FR-XIPO — the build folders of a launch stand on Docker
//! volumes.

use super::super::build_folders::{existing_volumes, volume_name};
use super::super::descriptor::VolumeMount;
use super::super::TurnKind;
use super::*;

/// What the volume operations of the recording runtime answer, and what they
/// were asked.
#[derive(Default)]
pub(super) struct VolumeScript {
    held: StdMutex<Vec<BuildVolume>>,
    /// The operation that fails: `list`, `create`, `remove`, `helper` for one
    /// that exits non-zero, or `helper_start` for one that does not start.
    fails: StdMutex<Option<&'static str>>,
    asked: StdMutex<Vec<String>>,
    helpers: StdMutex<Vec<descriptor::ContainerSpec>>,
    helper_timeouts: StdMutex<Vec<Duration>>,
}

impl VolumeScript {
    fn answer(&self, operation: &'static str, name: &str) -> Result<(), RuntimeError> {
        self.asked.lock().unwrap().push(format!("{operation} {name}").trim().to_string());
        if *self.fails.lock().unwrap() == Some(operation) {
            return Err(RuntimeError::LaunchFailed(format!("{operation} refused")));
        }
        Ok(())
    }

    pub(super) fn list(&self) -> Result<Vec<BuildVolume>, RuntimeError> {
        self.answer("list", "")?;
        Ok(self.held.lock().unwrap().clone())
    }

    pub(super) fn create(&self, volume: &BuildVolume) -> Result<(), RuntimeError> {
        self.answer("create", &volume.name)?;
        self.held.lock().unwrap().push(volume.clone());
        Ok(())
    }

    pub(super) fn remove(&self, name: &str) -> Result<(), RuntimeError> {
        self.answer("remove", name)?;
        self.held.lock().unwrap().retain(|volume| volume.name != name);
        Ok(())
    }

    /// The outcome of the helper container of EAC-FR-HVVJ, or `None` for the
    /// container of an agent.
    pub(super) fn helper(
        &self,
        request: &RunRequest<'_>,
    ) -> Option<Result<RuntimeOutcome, RuntimeError>> {
        let container = request.container?;
        if container.entrypoint.as_deref() != Some("chmod") {
            return None;
        }
        self.helpers.lock().unwrap().push(container.clone());
        self.helper_timeouts.lock().unwrap().push(request.timeout);
        self.asked.lock().unwrap().push("helper".to_string());
        let fails = *self.fails.lock().unwrap();
        if fails == Some("helper_start") {
            return Some(Err(RuntimeError::LaunchFailed("not started".to_string())));
        }
        let refused = fails == Some("helper");
        Some(Ok(RuntimeOutcome {
            stop_unconfirmed: false,
            end: RunEnd::Exited,
            exit_code: Some(i32::from(refused)),
            stdout: CapturedStream::default(),
            stderr: CapturedStream::default(),
        }))
    }

    /// The launch of an agent container, in the same list as the operations,
    /// so a test can read the order.
    pub(super) fn agent_started(&self) {
        let mut asked = self.asked.lock().unwrap();
        if !asked.is_empty() {
            asked.push("agent".to_string());
        }
    }

    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}

impl VolumeScript {
    /// Whether no volume operation ran.
    pub(super) fn is_untouched(&self) -> bool {
        self.asked().is_empty()
    }
}

/// EAC-FR-BRBW: the record of a launch that does not use the build folders.
pub(super) fn assert_noted_unused() {
    let message = "agent build folders are not used outside a Docker container";
    let page = crate::logging::BUFFER
        .query(&crate::logging::LogFilter::default(), None, 20_000)
        .expect("query");
    assert!(page
        .records
        .iter()
        .any(|r| r.message == message && r.level == crate::logging::LogLevel::Info));
}

/// A harness whose workspace is a repository that ignores `node_modules` and
/// `target`, tracks `kept/a.txt`, and whose project names `folders`.
fn harness_with(folders: &[&str]) -> Harness {
    let mut harness = harness_for("claude_code");
    harness.build_folders = folders.iter().map(|f| f.to_string()).collect();
    let workspace = harness.workspace();
    let repo = git2::Repository::init(&workspace).unwrap();
    std::fs::write(workspace.join(".gitignore"), "node_modules/\ntarget/\nkept/\n").unwrap();
    std::fs::create_dir(workspace.join("kept")).unwrap();
    std::fs::write(workspace.join("kept/a.txt"), "a").unwrap();
    let mut index = repo.index().unwrap();
    // Forced, as an author adds a file that a rule hides.
    index.add_all(["kept/a.txt"], git2::IndexAddOption::FORCE, None).unwrap();
    index.write().unwrap();
    harness
}

fn launch(harness: &Harness, runtime: &Arc<RecordingRuntime>, turn_kind: TurnKind) -> Recorded {
    launch_with(harness, runtime, turn_kind, None)
}

fn launch_with(
    harness: &Harness,
    runtime: &Arc<RecordingRuntime>,
    turn_kind: TurnKind,
    supplementary_mount: Option<SupplementaryMount>,
) -> Recorded {
    let executor =
        AgentCliExecutor::new(runtime.clone()).with_session_state_root(harness.sessions_root());
    block_on(executor.execute_agent_cli(
        &Silent,
        &harness.context(),
        AgentExecutionRequest {
            stage_overrides: None,
            steering: None,
            permissions: None,
            author_desk: None,
            pull_request_desk: None,
            exchange: None,
            sandbox_scope: None,
            turn_kind,
            execution_directory: harness.workspace(),
            task: task("go"),
            cancellation: CancellationToken::new(),
            activity: None,
            durable_output: None,
            supplementary_mount,
            milestone_seed: None,
            addressable_ids: Vec::new(),
        },
    ))
    .expect("runs");
    runtime.runs.lock().unwrap().last().cloned().expect("one agent run")
}

/// The records with `message` that hold `value` in `field`.
fn records(message: &str, field: &str, value: &str) -> Vec<crate::logging::LogRecord> {
    let page = crate::logging::BUFFER
        .query(&crate::logging::LogFilter::default(), None, 20_000)
        .expect("query");
    page.records
        .into_iter()
        .filter(|record| {
            record.message == message
                && record.fields.get(field).and_then(|v| v.as_str()) == Some(value)
        })
        .collect()
}

fn volume_arguments(recorded: &Recorded) -> Vec<String> {
    recorded.argv.iter().filter(|a| a.starts_with("type=volume,")).cloned().collect()
}

fn checkout_of(harness: &Harness) -> String {
    harness.workspace().canonicalize().unwrap().to_string_lossy().into_owned()
}

/// EAC-FR-BRBW, EAC-FR-13, EAC-FR-39: each turn that works in the working copy
/// gets one volume for each folder, and both backends describe the same mounts.
#[test]
fn a_turn_in_the_working_copy_gets_a_volume_for_each_folder() {
    for kind in [TurnKind::Work, TurnKind::MergeWork, TurnKind::Proof] {
        let harness = harness_with(&["node_modules", "src-tauri/target"]);
        let runtime = RecordingRuntime::replying(&valid_claude_stdout());
        let recorded = launch(&harness, &runtime, kind);
        let checkout = checkout_of(&harness);
        let expected: Vec<String> = ["node_modules", "src-tauri/target"]
            .iter()
            .map(|folder| {
                let name = volume_name(&checkout, folder);
                format!("type=volume,source={name},target={checkout}/{folder}")
            })
            .collect();
        assert_eq!(volume_arguments(&recorded), expected, "{kind:?}");

        let spec = recorded.container.expect("the specification");
        let config = engine_config(&spec, Vec::new());
        let mounts = config.host_config.unwrap().mounts.unwrap();
        let volumes: Vec<String> = mounts
            .iter()
            .filter(|m| m.typ == Some(bollard::models::MountType::VOLUME))
            .map(|m| {
                assert_eq!(m.read_only, Some(false));
                let (source, target) = (m.source.as_ref().unwrap(), m.target.as_ref().unwrap());
                format!("type=volume,source={source},target={target}")
            })
            .collect();
        assert_eq!(volumes, expected, "{kind:?}");
        // EAC-FR-VQMC: the mount points exist on the host.
        assert!(harness.workspace().join("src-tauri/target").is_dir());
    }
}

/// EAC-FR-BRBW: no other turn gets a volume, and no volume operation runs.
/// A project that names no folder is launched as it always was.
#[test]
fn no_other_launch_asks_for_a_volume() {
    let kinds = [
        TurnKind::Review,
        TurnKind::MergeReview,
        TurnKind::PrMaintenance,
        TurnKind::SemanticRebase,
    ];
    for kind in kinds {
        let harness = harness_with(&["node_modules"]);
        let runtime = RecordingRuntime::replying(&valid_claude_stdout());
        assert!(volume_arguments(&launch(&harness, &runtime, kind)).is_empty(), "{kind:?}");
        assert!(runtime.volumes.asked().is_empty(), "{kind:?}");
    }
    let harness = harness_with(&[]);
    let runtime = RecordingRuntime::replying(&valid_claude_stdout());
    assert!(volume_arguments(&launch(&harness, &runtime, TurnKind::Work)).is_empty());
    assert!(runtime.volumes.asked().is_empty());
}

/// EAC-FR-BRBW, EAC-FR-41: a `work` turn that is masked for its bundle gets no
/// volume.
#[test]
fn a_masked_work_turn_gets_no_volume() {
    let harness = harness_with(&["node_modules"]);
    let bundle = rebase_bundle(harness.sessions.path(), "bundle");
    let runtime = RecordingRuntime::replying(&valid_claude_stdout());
    let mount = SupplementaryMount::SemanticRebaseArtifact { host_path: bundle };
    let recorded = launch_with(&harness, &runtime, TurnKind::Work, Some(mount));
    assert!(volume_arguments(&recorded).is_empty());
    assert!(runtime.volumes.asked().is_empty());
}

/// EAC-FR-VQMC, EAC-FR-HYHG: a graduation run stands in a linked worktree,
/// whose rules and index are its own.
#[test]
fn a_linked_worktree_gets_its_volumes() {
    let mut harness = harness_for("claude_code");
    harness.build_folders = vec!["target".to_string(), "kept".to_string()];
    let workspace = harness.workspace().canonicalize().unwrap();
    let root = tempfile::tempdir().unwrap();
    linked_worktree_at(root.path(), &workspace);
    std::fs::write(workspace.join(".gitignore"), "target/\nkept/\n").unwrap();
    std::fs::create_dir(workspace.join("kept")).unwrap();
    std::fs::write(workspace.join("kept/a.txt"), "a").unwrap();
    let repo = git2::Repository::open(&workspace).unwrap();
    assert!(repo.is_worktree());
    let mut index = repo.index().unwrap();
    index.add_all(["kept/a.txt"], git2::IndexAddOption::FORCE, None).unwrap();
    index.write().unwrap();

    let runtime = RecordingRuntime::replying(&valid_claude_stdout());
    let recorded = launch(&harness, &runtime, TurnKind::Work);
    let targets: Vec<String> =
        recorded.container.unwrap().volumes.into_iter().map(|v| v.target).collect();
    assert_eq!(targets, [format!("{}/target", workspace.display())]);
}

/// EAC-FR-HYHG: the next launch in one working copy uses the same volumes and
/// creates none. The name depends on the working copy and on the folder.
#[test]
fn the_volumes_of_a_working_copy_are_used_again() {
    let harness = harness_with(&["node_modules", "target"]);
    let runtime = RecordingRuntime::replying(&valid_claude_stdout());
    let first = launch(&harness, &runtime, TurnKind::Work);
    let second = launch(&harness, &runtime, TurnKind::MergeWork);
    assert_eq!(volume_arguments(&first), volume_arguments(&second));
    let asked = runtime.volumes.asked();
    let kinds: Vec<&str> = asked.iter().map(|a| a.split(' ').next().unwrap()).collect();
    // EAC-FR-HVVJ: the helper runs before each agent, also for volumes that
    // exist, because an application can end between the create and the helper.
    assert_eq!(kinds, ["list", "create", "create", "helper", "agent", "list", "helper", "agent"]);
    for volume in runtime.volumes.held.lock().unwrap().iter() {
        assert_eq!(volume.checkout, checkout_of(&harness));
        assert!(volume.name.starts_with("synthesis-build-"));
    }

    let names = [
        volume_name("/w/a", "target"),
        volume_name("/w/b", "target"),
        volume_name("/w/a", "dist"),
        // One text where the separator is a slash.
        volume_name("/w/a", "b/target"),
        volume_name("/w/a/b", "target"),
    ];
    let distinct: std::collections::BTreeSet<_> = names.iter().collect();
    assert_eq!(distinct.len(), names.len());
}

/// EAC-FR-VQMC: a folder that fails a condition is left out alone, and the
/// launch goes on with the other folders.
#[cfg(unix)]
#[test]
fn a_folder_that_fails_a_condition_stays_on_the_host() {
    let harness = harness_with(&[
        "node_modules",
        // No rule hides it.
        "visible",
        // The repository tracks a file in it.
        "kept",
        // It is a link, it lies under a link, and it is a file.
        "a/target",
        "link/target",
        "b/target",
        // It is a link to a folder of the same working copy.
        "c/target",
        "target",
    ]);
    let workspace = harness.workspace();
    let elsewhere = tempfile::tempdir().unwrap();
    std::fs::create_dir(workspace.join("a")).unwrap();
    std::os::unix::fs::symlink(elsewhere.path(), workspace.join("a/target")).unwrap();
    std::os::unix::fs::symlink(elsewhere.path(), workspace.join("link")).unwrap();
    std::fs::create_dir(workspace.join("b")).unwrap();
    std::fs::write(workspace.join("b/target"), "file").unwrap();
    std::fs::create_dir_all(workspace.join("c/real")).unwrap();
    std::os::unix::fs::symlink("real", workspace.join("c/target")).unwrap();

    let runtime = RecordingRuntime::replying(&valid_claude_stdout());
    let recorded = launch(&harness, &runtime, TurnKind::Work);
    let targets: Vec<String> =
        recorded.container.unwrap().volumes.into_iter().map(|v| v.target).collect();
    let checkout = checkout_of(&harness);
    assert_eq!(targets, [format!("{checkout}/node_modules"), format!("{checkout}/target")]);
    assert!(!workspace.join("visible").exists(), "a folder left out is not made");
    for (folder, reason) in [
        ("visible", "not_ignored"),
        ("kept", "holds_tracked_files"),
        ("a/target", "not_a_folder"),
        ("link/target", "not_a_folder"),
        ("b/target", "not_a_folder"),
        ("c/target", "not_a_folder"),
    ] {
        let found = records("agent build folder stays on the host", "folder", folder);
        assert!(
            found.iter().any(|r| r.level == crate::logging::LogLevel::Warn
                && r.fields.get("reason").and_then(|v| v.as_str()) == Some(reason)),
            "{folder}: {found:?}"
        );
    }
    assert!(std::fs::read_dir(elsewhere.path()).unwrap().next().is_none());
}

/// EAC-FR-VQMC: a directory that is no repository has no rules to check, so no
/// folder is mounted.
#[test]
fn a_directory_with_no_repository_gets_no_volume() {
    let mut harness = harness_for("claude_code");
    harness.build_folders = vec!["target".to_string()];
    let runtime = RecordingRuntime::replying(&valid_claude_stdout());
    assert!(volume_arguments(&launch(&harness, &runtime, TurnKind::Work)).is_empty());
    assert_eq!(runtime.volumes.asked(), ["list", "agent"]);
}

/// EAC-FR-HVVJ: the helper runs as user 0 with the volumes as its only mounts,
/// with every capability dropped, with no network, and before the agent.
#[test]
fn a_helper_makes_each_volume_writable() {
    let harness = harness_with(&["node_modules", "target"]);
    let runtime = RecordingRuntime::replying(&valid_claude_stdout());
    let recorded = launch(&harness, &runtime, TurnKind::Work);
    let helpers = runtime.volumes.helpers.lock().unwrap().clone();
    assert_eq!(helpers.len(), 1);
    assert_eq!(*runtime.volumes.helper_timeouts.lock().unwrap(), [Duration::from_secs(30)]);
    assert_eq!(runtime.volumes.asked().last().map(String::as_str), Some("agent"));
    let helper = &helpers[0];
    let agent = recorded.container.unwrap();
    assert_eq!(helper.image, agent.image);
    assert_eq!(helper.user(), "0:0");
    assert!(helper.mounts.is_empty(), "no host directory reaches the helper");
    let names = |volumes: &[VolumeMount]| -> Vec<String> {
        volumes.iter().map(|v| v.name.clone()).collect()
    };
    assert_eq!(names(&helper.volumes), names(&agent.volumes));
    let argv = helper.docker_run_args();
    for pair in
        [["--network", "none"], ["--cap-drop", "ALL"], ["--security-opt", "no-new-privileges"]]
    {
        assert!(argv.windows(2).any(|w| w == pair), "{pair:?} in {argv:?}");
    }
    let targets: Vec<String> = helper.volumes.iter().map(|v| v.target.clone()).collect();
    assert_eq!(helper.vendor_args[..2], ["-v", "0777"]);
    assert_eq!(helper.vendor_args[2..], targets);
}

/// EAC-FR-WVBY: the volume of a working copy that is gone is removed. One that
/// is still there stays, and so does a volume this module did not name.
#[test]
fn the_volumes_of_a_removed_working_copy_are_removed() {
    let harness = harness_with(&["target"]);
    let other = tempfile::tempdir().unwrap();
    let gone = other.path().join("gone").to_string_lossy().into_owned();
    let runtime = RecordingRuntime::replying(&valid_claude_stdout());
    let volume = |name: &str, checkout: &str| BuildVolume {
        name: name.to_string(),
        checkout: checkout.to_string(),
    };
    *runtime.volumes.held.lock().unwrap() = vec![
        volume("synthesis-build-gone", &gone),
        volume("synthesis-build-here", &other.path().to_string_lossy()),
        volume("someone-else", &gone),
        volume("synthesis-build-blank", ""),
    ];
    launch(&harness, &runtime, TurnKind::Work);
    let created = format!("create {}", volume_name(&checkout_of(&harness), "target"));
    assert_eq!(
        runtime.volumes.asked(),
        ["list", "remove synthesis-build-gone", created.as_str(), "helper", "agent"]
    );
}

/// EAC-FR-WVBY: a removal that Docker refuses changes nothing for the launch.
#[test]
fn a_refused_removal_does_not_stop_the_volumes() {
    let harness = harness_with(&["target"]);
    let runtime = RecordingRuntime::replying(&valid_claude_stdout());
    *runtime.volumes.held.lock().unwrap() = vec![BuildVolume {
        name: "synthesis-build-used".to_string(),
        checkout: harness.workspace().join("gone").to_string_lossy().into_owned(),
    }];
    *runtime.volumes.fails.lock().unwrap() = Some("remove");
    assert_eq!(volume_arguments(&launch(&harness, &runtime, TurnKind::Work)).len(), 1);
    assert!(runtime.volumes.asked().contains(&"remove synthesis-build-used".to_string()));
    let refused = records(
        "build folder volume of a removed working copy was not removed",
        "volume",
        "synthesis-build-used",
    );
    assert!(refused.iter().any(|r| r.level == crate::logging::LogLevel::Debug));
}

/// EAC-FR-JILL: each failure gives a launch with no volume, and not an error.
#[test]
fn a_volume_failure_does_not_fail_the_launch() {
    for operation in ["list", "create", "helper", "helper_start"] {
        let harness = harness_with(&["node_modules", "target"]);
        let runtime = RecordingRuntime::replying(&valid_claude_stdout());
        *runtime.volumes.fails.lock().unwrap() = Some(operation);
        let recorded = launch(&harness, &runtime, TurnKind::Work);
        assert!(volume_arguments(&recorded).is_empty(), "{operation}");
        let removed = runtime.removed.lock().unwrap().clone();
        if operation.starts_with("helper") {
            // EAC-FR-26: the failed helper is removed, and then the agent.
            assert_eq!(removed.len(), 2, "{operation}");
            assert_eq!(removed[0], runtime.volumes.helpers.lock().unwrap()[0].name);
        } else {
            assert_eq!(removed.len(), 1, "{operation}");
        }
    }
    let cause = "create: LaunchFailed(\"create refused\")";
    let message = "agent build folders stay on the host because a volume is not usable";
    let warned = records(message, "cause", cause);
    assert!(warned.iter().any(|r| r.level == crate::logging::LogLevel::Warn));
}

/// EAC-FR-XIPO: an interactive launch gets the volumes that exist for its
/// checkout and a current folder, and it makes and removes none.
#[test]
fn an_interactive_launch_gets_the_volumes_that_exist() {
    let runtime = RecordingRuntime::replying("");
    let checkout = Path::new("/w/a");
    let folders = ["node_modules".to_string(), "target".to_string()];
    let held = |folder: &str, checkout: &str| BuildVolume {
        name: volume_name(checkout, folder),
        checkout: checkout.to_string(),
    };
    *runtime.volumes.held.lock().unwrap() =
        vec![held("target", "/w/a"), held("node_modules", "/w/b"), held("old", "/w/a")];
    let found = block_on(existing_volumes(runtime.as_ref(), checkout, "/workspace", &folders));
    assert_eq!(
        found,
        [VolumeMount {
            name: volume_name("/w/a", "target"),
            target: "/workspace/target".to_string()
        }]
    );
    assert_eq!(runtime.volumes.asked(), ["list"]);

    // A project with no folders asks nothing, and a failure gives none.
    assert!(block_on(existing_volumes(runtime.as_ref(), checkout, "/workspace", &[])).is_empty());
    assert_eq!(runtime.volumes.asked(), ["list"]);
    *runtime.volumes.fails.lock().unwrap() = Some("list");
    let none = block_on(existing_volumes(runtime.as_ref(), checkout, "/workspace", &folders));
    assert!(none.is_empty());
}

/// EAC-FR-XIPO, EAC-FR-HYHG: a terminal finds the volumes that a turn in the
/// same checkout made.
#[test]
fn a_terminal_finds_the_volumes_of_a_turn() {
    let harness = harness_with(&["node_modules", "target"]);
    let runtime = RecordingRuntime::replying(&valid_claude_stdout());
    let turn = launch(&harness, &runtime, TurnKind::Work).container.unwrap().volumes;
    let checkout = harness.workspace().canonicalize().unwrap();
    let found = block_on(existing_volumes(
        runtime.as_ref(),
        &checkout,
        &checkout.to_string_lossy(),
        &harness.build_folders,
    ));
    assert_eq!(found, turn);
}

/// EAC-FR-HYHG, EAC-FR-HVVJ: with a real Docker, the host user writes to the
/// volume, the file is there for the next container, and the host folder stays
/// empty. Run it with `cargo nextest run --run-ignored only build_volume_real`.
/// It needs the image `alpine:3`.
#[cfg(unix)]
#[test]
#[ignore = "needs a Docker daemon and the image alpine:3"]
fn build_volume_real_keeps_a_file_between_containers() {
    use super::super::build_folders::{volumes_for, BuildFolderLaunch};

    let harness = harness_with(&["target"]);
    let checkout = harness.workspace().canonicalize().unwrap();
    let workspace = checkout.to_string_lossy().into_owned();
    let docker = HostDockerCli::default();
    let name = volume_name(&workspace, "target");
    // Removed also where an assertion below fails.
    struct Cleanup(String);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let docker = HostDockerCli::default();
            let _ = block_on(docker.remove_build_volume(&self.0));
        }
    }
    let cleanup = Cleanup(name.clone());
    let run = |script: &str| {
        let volumes = block_on(volumes_for(
            &Silent,
            &docker,
            BuildFolderLaunch {
                fs: &harness.fs,
                image: "alpine:3",
                checkout: &checkout,
                workspace: &workspace,
                folders: &harness.build_folders,
                cancel: CancellationToken::new(),
            },
        ));
        assert_eq!(volumes.len(), 1, "the volume is ready");
        let (host_uid, host_gid) = descriptor::host_ids();
        let spec = descriptor::ContainerSpec {
            name: descriptor::unique_container_name(),
            image: "alpine:3".to_string(),
            host_uid,
            host_gid,
            workdir: workspace.clone(),
            mounts: vec![descriptor::BindMount {
                source: workspace.clone(),
                target: workspace.clone(),
                read_only: false,
            }],
            volumes,
            groups: Vec::new(),
            extra_hosts: Vec::new(),
            env_names: Vec::new(),
            env_literals: Vec::new(),
            vendor_args: vec!["-c".to_string(), script.to_string()],
            entrypoint: Some("sh".to_string()),
            network: descriptor::HELPER_NETWORK,
        };
        let argv = spec.docker_run_args();
        let env = BTreeMap::new();
        let outcome = block_on(docker.run(RunRequest {
            argv: &argv,
            container: Some(&spec),
            env: &env,
            stdin: &[],
            timeout: Duration::from_secs(20),
            cancel: CancellationToken::new(),
            stdout_limit: 4096,
            stderr_limit: 4096,
            observer: None,
            final_event: None,
        }))
        .unwrap();
        let said = String::from_utf8_lossy(&outcome.stderr.bytes).into_owned();
        assert_eq!(outcome.exit_code, Some(0), "{said}");
        String::from_utf8_lossy(&outcome.stdout.bytes).trim().to_string()
    };
    run("mkdir target/debug && echo warm > target/debug/a");
    let volume = BuildVolume { name: name.clone(), checkout: workspace.clone() };
    assert!(block_on(docker.build_volumes()).unwrap().contains(&volume), "the list is read back");
    assert_eq!(run("cat target/debug/a"), "warm");
    assert!(std::fs::read_dir(checkout.join("target")).unwrap().next().is_none());
    drop(cleanup);
    assert!(!block_on(docker.build_volumes()).unwrap().contains(&volume), "it is removed");
}
