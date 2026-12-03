//! The launch agent of the application bundle, through `SMAppService` and
//! `launchctl` (TRS-FR-GJTU, TRS-FR-GGBW, TRS-FR-QTXR).

use std::panic::AssertUnwindSafe;
use std::path::PathBuf;

use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2_foundation::{NSError, NSString};

use super::agent::{parse_job, AgentStatus, JobInfo, ServerAgent, LABEL, PLIST_NAME};
use super::runner::{run_bounded, CALL_TIMEOUT};

// `SMAppService` is in this framework, which nothing else links.
#[link(name = "ServiceManagement", kind = "framework")]
unsafe extern "C" {}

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

/// The service target of the agent's launchd job.
fn job_target() -> String {
    // SAFETY: `getuid` has no precondition and cannot fail.
    let uid = unsafe { libc::getuid() };
    format!("gui/{uid}/{LABEL}")
}

/// `SMAppServiceStatus` as a number, or `None` where macOS gives none.
fn raw_status() -> Option<isize> {
    let service = service()?;
    objc2::exception::catch(AssertUnwindSafe(|| {
        // SAFETY: `status` is an `NSInteger` property of `SMAppService`.
        let status: isize = unsafe { msg_send![&*service, status] };
        status
    }))
    .ok()
}

/// The `SMAppServiceStatus` values: 0 not registered, 1 enabled, 2 requires
/// approval, 3 not found.
pub fn status_of(raw: Option<isize>) -> AgentStatus {
    match raw {
        Some(0) => AgentStatus::NotRegistered,
        Some(1) => AgentStatus::Enabled,
        Some(2) => AgentStatus::RequiresApproval,
        _ => AgentStatus::NotFound,
    }
}

impl ServerAgent for BundleAgent {
    fn available(&self) -> Result<(), &'static str> {
        if !self.has_plist() {
            return Err("no_bundle");
        }
        if !self.service_available() {
            return Err("macos_too_old");
        }
        Ok(())
    }

    fn has_plist(&self) -> bool {
        bundle_has_plist()
    }

    fn service_available(&self) -> bool {
        service_class().is_some()
    }

    fn status(&self) -> AgentStatus {
        status_of(raw_status())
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
        let mut command = std::process::Command::new("/bin/launchctl");
        command.args(["kickstart", &job_target()]);
        run_bounded(command, CALL_TIMEOUT).map(|_| ()).map_err(|_| "agent_start_failed")
    }

    fn job(&self) -> JobInfo {
        let mut command = std::process::Command::new("/bin/launchctl");
        command.args(["print", &job_target()]);
        match run_bounded(command, CALL_TIMEOUT) {
            Ok(text) => parse_job(&text),
            Err(_) => JobInfo { state: "not_loaded".into(), pid: None },
        }
    }

    fn open_settings(&self) -> Result<(), &'static str> {
        let class = service_class().ok_or("platform_unsupported")?;
        objc2::exception::catch(AssertUnwindSafe(|| {
            // SAFETY: `openSystemSettingsLoginItems` is a class method of
            // `SMAppService` with no argument and no result.
            let _: () = unsafe { msg_send![class, openSystemSettingsLoginItems] };
        }))
        .map_err(|_| "open_failed")
    }
}
