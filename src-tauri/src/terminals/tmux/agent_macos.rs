//! The launch agent of the application bundle, through `SMAppService` and
//! `launchctl` (TRS-FR-GJTU, TRS-FR-GGBW, TRS-FR-QTXR).

use std::panic::AssertUnwindSafe;
use std::path::PathBuf;

use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2_foundation::{NSError, NSString};

use super::agent::{ServerAgent, LABEL, PLIST_NAME};
use super::runner::{run_bounded, CALL_TIMEOUT};

// `SMAppService` is in this framework, which nothing else links.
#[link(name = "ServiceManagement", kind = "framework")]
unsafe extern "C" {}

/// `SMAppServiceStatusEnabled`.
const STATUS_ENABLED: isize = 1;

/// The launch agent of the bundle that holds this executable.
pub struct BundleAgent;

/// The `.app` folder that holds the running executable, or `None` where the
/// executable is not in a bundle, as with `pnpm tauri dev`.
fn bundle_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let macos = exe.parent()?;
    let contents = macos.parent()?;
    let bundle = contents.parent()?;
    let in_bundle = macos.file_name()? == "MacOS"
        && contents.file_name()? == "Contents"
        && bundle.extension()? == "app";
    in_bundle.then(|| bundle.to_path_buf())
}

/// TRS-FR-GJTU: whether the bundle ships the agent's plist.
fn bundle_has_plist() -> bool {
    bundle_dir().is_some_and(|bundle| {
        let plist = bundle.join("Contents/Library/LaunchAgents").join(PLIST_NAME);
        crate::fs::probe_entry_is_dir(&plist) == Some(false)
    })
}

/// The `SMAppService` class, which macOS 13 and later have.
fn service_class() -> Option<&'static AnyClass> {
    AnyClass::get(c"SMAppService")
}

/// The `SMAppService` of the agent, or `None` where macOS gives none or
/// raises an exception.
fn service() -> Option<Retained<AnyObject>> {
    let class = service_class()?;
    let name = NSString::from_str(PLIST_NAME);
    objc2::exception::catch(AssertUnwindSafe(|| {
        // SAFETY: `agentServiceWithPlistName:` takes an `NSString` and returns
        // an `SMAppService` instance or nil.
        let service: Option<Retained<AnyObject>> =
            unsafe { msg_send![class, agentServiceWithPlistName: &*name] };
        service
    }))
    .ok()
    .flatten()
}

impl ServerAgent for BundleAgent {
    fn available(&self) -> Result<(), &'static str> {
        if !bundle_has_plist() {
            return Err("no_bundle");
        }
        if service_class().is_none() {
            return Err("macos_too_old");
        }
        Ok(())
    }

    fn enabled(&self) -> bool {
        let Some(service) = service() else { return false };
        objc2::exception::catch(AssertUnwindSafe(|| {
            // SAFETY: `status` is an `NSInteger` property of `SMAppService`.
            let status: isize = unsafe { msg_send![&*service, status] };
            status
        }))
        .is_ok_and(|status| status == STATUS_ENABLED)
    }

    fn register(&self) -> Result<(), &'static str> {
        let service = service().ok_or("agent_register_refused")?;
        let registered = objc2::exception::catch(AssertUnwindSafe(|| {
            // SAFETY: `registerAndReturnError:` returns a BOOL and sets the
            // error on failure, which the `_` form turns into `Err`.
            let result: Result<(), Retained<NSError>> =
                unsafe { msg_send![&*service, registerAndReturnError: _] };
            result.is_ok()
        }));
        match registered {
            Ok(true) => Ok(()),
            _ => Err("agent_register_refused"),
        }
    }

    fn start(&self) -> Result<(), &'static str> {
        // SAFETY: `getuid` has no precondition and cannot fail.
        let uid = unsafe { libc::getuid() };
        let mut command = std::process::Command::new("/bin/launchctl");
        command.args(["kickstart", &format!("gui/{uid}/{LABEL}")]);
        run_bounded(command, CALL_TIMEOUT).map(|_| ()).map_err(|_| "agent_start_failed")
    }
}
