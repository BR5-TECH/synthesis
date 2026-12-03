//! DGC-FR-ZBHK: the Application section.

use super::{yes_no, Context, DiagnosticItem, Status};

pub fn rows(_context: &Context) -> Vec<DiagnosticItem> {
    vec![
        DiagnosticItem::new("Version", env!("CARGO_PKG_VERSION"), Status::Info),
        DiagnosticItem::new("Operating system", std::env::consts::OS, Status::Info),
        DiagnosticItem::new(
            "Operating system version",
            os_version().unwrap_or_else(|| "unknown".into()),
            Status::Info,
        ),
        DiagnosticItem::new("Architecture", std::env::consts::ARCH, Status::Info),
        DiagnosticItem::new("Runs from a bundle", yes_no(in_bundle()), Status::Info),
    ]
}

/// Whether the executable is in an application bundle (macOS) or an AppImage
/// (Linux).
fn in_bundle() -> bool {
    if cfg!(target_os = "macos") {
        std::env::current_exe()
            .ok()
            .is_some_and(|exe| exe.to_string_lossy().contains(".app/Contents/MacOS/"))
    } else {
        std::env::var_os("APPIMAGE").is_some()
    }
}

/// The product version of macOS, or the kernel release elsewhere.
#[cfg(target_os = "macos")]
fn os_version() -> Option<String> {
    let mut buffer = [0u8; 64];
    let mut size = buffer.len();
    // SAFETY: the name is a NUL-terminated string, and `buffer` holds `size`
    // bytes, which the call writes at most.
    let status = unsafe {
        libc::sysctlbyname(
            c"kern.osproductversion".as_ptr(),
            buffer.as_mut_ptr().cast(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    if status != 0 {
        return None;
    }
    let text = std::ffi::CStr::from_bytes_until_nul(&buffer[..size.min(buffer.len())]).ok()?;
    Some(text.to_string_lossy().into_owned())
}

#[cfg(all(unix, not(target_os = "macos")))]
fn os_version() -> Option<String> {
    // SAFETY: `uname` fills the zeroed struct and has no other precondition.
    let mut name: libc::utsname = unsafe { std::mem::zeroed() };
    if unsafe { libc::uname(&mut name) } != 0 {
        return None;
    }
    // SAFETY: `uname` writes a NUL-terminated string into `release`.
    let release = unsafe { std::ffi::CStr::from_ptr(name.release.as_ptr()) };
    Some(release.to_string_lossy().into_owned())
}

#[cfg(not(unix))]
fn os_version() -> Option<String> {
    None
}
