//! EAC-FR-BRBW: a launch in a VM uses no build folder volume, and says so.

use super::*;

#[test]
fn a_sandbox_launch_asks_for_no_build_volume() {
    let mut harness = harness_for("claude_code");
    harness.build_folders = vec!["target".to_string()];
    let docker = RecordingRuntime::replying("");
    let sandbox = RecordingSandbox::replying(&valid_claude_stdout());
    launch(&harness, docker.clone(), sandbox.clone(), microsandbox(), scope(), TurnKind::Work)
        .expect("runs");
    assert!(docker.volumes.is_untouched());
    assert!(!sandbox.only_boot().mounts.iter().any(|m| m.target.ends_with("/target")));
    build_folder_volumes::assert_noted_unused();
}
