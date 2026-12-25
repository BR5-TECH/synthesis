//! The tools of a host that the author has (REX-FR-QMXA).

use super::world::Scripted;
use crate::agentic::SecretString;
use crate::compute::host_tools::{act_with, install, plan, Act, Rights};
use crate::compute::{ERR_SUDO_PASSWORD, ERR_SUDO_PERMISSION, ERR_TOOL_MISSING};

fn host(marker: &'static str, says: &'static str, status: u32) -> Scripted {
    let host = Scripted::default();
    host.answers.lock().unwrap().push((marker, says, status));
    host
}

// REX-FR-QMXA, REX-FR-HWBP, CPV-FR-TSSH: the application installs only with
// `apt-get` and with the rights of an administrator, for which `sudo` can ask. An
// installation that fails says why.
#[tokio::test]
async fn an_installation_needs_the_package_program_and_the_rights() {
    let missing = ["docker".to_string()];
    for (says, possible, needs_password) in [
        ("apt-get\nrights\n", true, false),
        ("apt-get\nasks\n", false, true),
        ("apt-get\n", false, false),
        ("dnf\nrights\n", false, false),
        ("dnf\nasks\n", false, false),
        ("", false, false),
    ] {
        let planned = plan(&host("sudo -n true", says, 0), &missing).await.unwrap();
        let got = (planned.possible, planned.needs_password);
        assert_eq!(got, (possible, needs_password), "{says:?}");
        assert!(planned.command.contains("docker"), "{says:?}");
    }

    let refused =
        install(&host("usermod", "E: no space left on device", 1), None).await.unwrap_err();
    assert_eq!(refused.code, ERR_TOOL_MISSING);
    assert!(refused.message.contains("no space left on device"), "{refused}");
}

// REX-FR-HWBP, REX-FR-YCNV: the password goes only to the standard input. One that
// the host refuses gets one try, and then nothing is installed.
#[tokio::test]
async fn a_password_goes_to_sudo_alone() {
    let password = |text: &str| SecretString::new(text.to_string());
    let good = Scripted::default();
    install(&good, Some(&password("open sesame"))).await.unwrap();
    assert_eq!(*good.inputs.lock().unwrap(), ["open sesame\n", "open sesame\n"]);
    assert!(good.scripts.lock().unwrap().iter().all(|script| !script.contains("sesame")));

    for (entered, says, code, tries) in [
        ("wrong", "Sorry, try again.\nsudo: 1 incorrect password attempt", ERR_SUDO_PASSWORD, 1),
        ("wrong", "sudo: Authentication failed, try again.", ERR_SUDO_PASSWORD, 1),
        ("wrong", "sudo-rs: PAM error: Permission denied", ERR_SUDO_PASSWORD, 1),
        ("right", "me is not in the sudoers file.", ERR_SUDO_PERMISSION, 1),
        ("right", "sudo-rs: I'm sorry me. I'm afraid I can't do that", ERR_SUDO_PERMISSION, 1),
        ("two\nlines", "", ERR_SUDO_PASSWORD, 0),
    ] {
        let host = host("sudo -k", says, 1);
        let refused = install(&host, Some(&password(entered))).await.unwrap_err();
        assert_eq!(refused.code, code, "{says}");
        assert!(!refused.message.contains(entered), "{refused}");
        assert_eq!(host.scripts.lock().unwrap().len(), tries, "{says}");
    }
}

// REX-FR-HWBP, RNV-FR-JTQK: a password goes only to a host that asks for it, and a
// host that asks gets nothing before the author enters one.
#[test]
fn the_rights_on_a_host_decide_who_gets_a_password() {
    let password = SecretString::new("open sesame".to_string());
    for (rights, entered, expected) in [
        (Rights::Has, None, "go"),
        (Rights::Has, Some(&password), "go"),
        (Rights::Asks, None, "needs a password"),
        (Rights::Asks, Some(&password), "go with open sesame"),
        (Rights::Never, None, "by hand"),
        (Rights::Never, Some(&password), "by hand"),
    ] {
        let act = match act_with(rights, entered) {
            Act::Go(None) => "go".to_string(),
            Act::Go(Some(password)) => format!("go with {}", password.expose()),
            Act::NeedsPassword => "needs a password".to_string(),
            Act::ByHand => "by hand".to_string(),
        };
        assert_eq!(act, expected, "{rights:?} {}", entered.is_some());
    }
}
