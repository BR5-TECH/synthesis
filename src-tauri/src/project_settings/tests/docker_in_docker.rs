//! The Docker-in-Docker settings (PSS-FR-DIND, PSS-FR-QWTN, PSS-FR-VRHC,
//! PSS-FR-MTJE). `local_store.rs` tests what each project-local save has in
//! common, PSS-FR-16 included.

use super::*;

fn root_of(dir: &TempDir) -> crate::fs::RootFs {
    crate::fs::RootFs::for_root(dir.path())
}

fn settings(enabled: bool, socket_path: &str, host_gateway: bool) -> DockerInDockerSettings {
    DockerInDockerSettings {
        enabled,
        socket_path: socket_path.to_string(),
        host_gateway,
        under_microsandbox: UnderMicrosandbox::VmDaemon,
    }
}

fn with_choice(
    settings: DockerInDockerSettings,
    choice: UnderMicrosandbox,
) -> DockerInDockerSettings {
    DockerInDockerSettings { under_microsandbox: choice, ..settings }
}

// PSS-FR-DIND: a worktree with nothing stored is disabled, with the default
// path, the gateway off, and the daemon in the VM under Microsandbox.
#[test]
fn an_unconfigured_worktree_is_disabled() {
    let dir = TempDir::new().unwrap();
    let loaded = load_docker_in_docker_settings_from(&root_of(&dir));
    assert_eq!(loaded, settings(false, "", false));
    assert!(!dir.path().join(".synthesis/local.toml").exists());
}

// PSS-FR-DIND, PSS-FR-QWTN: the four values round trip through local.toml as
// one record and never reach project.toml. The stored text of each Microsandbox
// choice is its snake_case name. PSS-FR-VRHC: the save never checks that the
// socket exists, and no such socket exists here.
#[test]
fn the_four_values_round_trip_in_local_toml_only() {
    let dir = TempDir::new().unwrap();
    for (choice, stored) in
        [(UnderMicrosandbox::HostSocket, "host_socket"), (UnderMicrosandbox::VmDaemon, "vm_daemon")]
    {
        let saved = with_choice(settings(true, "/not/there/docker.sock", true), choice);
        save_docker_in_docker_settings_to(&root_of(&dir), saved.clone()).unwrap();

        assert_eq!(load_docker_in_docker_settings_from(&root_of(&dir)), saved, "{stored}");
        assert_eq!(
            read_docker_in_docker_settings(&root_of(&dir)).under_microsandbox,
            choice,
            "{stored}"
        );
        let local = std::fs::read_to_string(dir.path().join(".synthesis/local.toml")).unwrap();
        assert!(local.contains("docker_in_docker"), "{local}");
        assert!(local.contains(&format!("underMicrosandbox = \"{stored}\"")), "{local}");
    }
    assert!(!dir.path().join(".synthesis/project.toml").exists(), "project.toml is untouched");
    assert!(dir.path().join(".synthesis/.gitignore").is_file(), "local.toml stays ignored");
}

// PSS-FR-QWTN: one damaged value, or a stored choice that is not known, reads as
// its default and costs only itself.
#[test]
fn a_damaged_value_reads_as_its_default_and_costs_only_itself() {
    for (name, stored, expected) in [
        (
            "a text switch",
            "enabled = \"yes\"\nsocketPath = \"/a/b.sock\"\nhostGateway = true\n",
            settings(false, "/a/b.sock", true),
        ),
        (
            "an unknown choice",
            "enabled = true\nsocketPath = \"/a/b.sock\"\nhostGateway = true\n\
             underMicrosandbox = \"host_root\"\n",
            settings(true, "/a/b.sock", true),
        ),
    ] {
        let dir = TempDir::new().unwrap();
        std::fs::create_dir_all(dir.path().join(".synthesis")).unwrap();
        std::fs::write(
            dir.path().join(".synthesis/local.toml"),
            format!("[docker_in_docker]\n{stored}"),
        )
        .unwrap();
        assert_eq!(load_docker_in_docker_settings_from(&root_of(&dir)), expected, "{name}");
    }
}

// PSS-FR-VRHC: the path is trimmed, and a broken path is refused with nothing
// written.
#[test]
fn a_broken_socket_path_is_refused_and_nothing_is_written() {
    let dir = TempDir::new().unwrap();
    for path in ["docker.sock", "relative/docker.sock", "/a,b/docker.sock", "/a\nb"] {
        let refused =
            save_docker_in_docker_settings_to(&root_of(&dir), settings(true, path, false));
        assert_eq!(refused, Err(ERR_DOCKER_SOCKET_PATH_INVALID.to_string()), "{path:?}");
    }
    assert!(!dir.path().join(".synthesis/local.toml").exists());

    save_docker_in_docker_settings_to(&root_of(&dir), settings(true, "  /a/d.sock  ", false))
        .unwrap();
    assert_eq!(load_docker_in_docker_settings_from(&root_of(&dir)).socket_path, "/a/d.sock");
}

// PSS-FR-MTJE, PSS-FR-QWTN: an empty path reads as the platform default.
#[cfg(unix)]
#[test]
fn an_empty_path_reads_as_the_platform_default() {
    let dir = TempDir::new().unwrap();
    save_docker_in_docker_settings_to(&root_of(&dir), settings(true, "", true)).unwrap();
    let read = read_docker_in_docker_settings(&root_of(&dir));
    assert_eq!(read.effective_socket_path, "/var/run/docker.sock");
    assert_eq!(read.socket_path, "");

    save_docker_in_docker_settings_to(&root_of(&dir), settings(true, "/x/d.sock", true)).unwrap();
    assert_eq!(read_docker_in_docker_settings(&root_of(&dir)).effective_socket_path, "/x/d.sock");
}

// PSS-FR-QWTN: the support level follows the platform.
#[test]
fn the_support_level_follows_the_platform() {
    let expected = if cfg!(target_os = "macos") {
        DockerInDockerSupport::BestEffort
    } else if cfg!(unix) {
        DockerInDockerSupport::Supported
    } else {
        DockerInDockerSupport::Unsupported
    };
    assert_eq!(platform_support(), expected);
}

// PSS-FR-VRHC: a save whose choice is not `vm_daemon` or `host_socket` is
// refused at the command boundary, so nothing is written.
#[test]
fn an_unknown_choice_is_refused_by_the_save_command() {
    let refused = serde_json::from_value::<DockerInDockerSettings>(serde_json::json!({
        "enabled": true, "socketPath": "", "hostGateway": false, "underMicrosandbox": "privileged",
    }));
    assert!(refused.is_err());
    let accepted = serde_json::from_value::<DockerInDockerSettings>(serde_json::json!({
        "enabled": true, "socketPath": "", "hostGateway": false, "underMicrosandbox": "host_socket",
    }))
    .unwrap();
    assert_eq!(accepted.under_microsandbox, UnderMicrosandbox::HostSocket);
}
