//! The tools of a host that the author has (REX-FR-QMXA).

use super::world::Scripted;
use crate::compute::host_tools::{install, plan};
use crate::compute::ERR_TOOL_MISSING;

fn host(marker: &'static str, says: &'static str, status: u32) -> Scripted {
    let host = Scripted::default();
    host.answers.lock().unwrap().push((marker, says, status));
    host
}

// REX-FR-QMXA, CPV-FR-TSSH: the application installs only with `apt-get` and with
// a `sudo` that asks nothing. An installation that fails says why.
#[tokio::test]
async fn an_installation_needs_the_package_program_and_the_rights() {
    let missing = ["docker".to_string()];
    for (says, possible) in [
        ("apt-get\nrights\n", true),
        ("apt-get\n", false),
        ("dnf\nrights\n", false),
        ("rights\n", false),
        ("", false),
    ] {
        let planned = plan(&host("sudo -n true", says, 0), &missing).await.unwrap();
        assert_eq!(planned.possible, possible, "{says:?}");
        assert!(planned.command.contains("docker"), "{says:?}");
    }

    let refused = install(&host("usermod", "E: no space left on device", 1)).await.unwrap_err();
    assert_eq!(refused.code, ERR_TOOL_MISSING);
    assert!(refused.message.contains("no space left on device"), "{refused}");
}
