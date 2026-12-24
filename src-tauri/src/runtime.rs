//! The runtime of this build (`RNB-remote-service-build.md` RNB-FR-FEAT).
//!
//! The desktop application draws windows with the web view of the platform. The
//! service of a remote environment has no window system. A command that names
//! no runtime uses the one of its build, through the alias below.

#[cfg(feature = "windowless")]
pub mod windowless;

#[cfg(feature = "desktop")]
pub type AppRuntime = tauri::Wry;
#[cfg(all(feature = "windowless", not(feature = "desktop")))]
pub type AppRuntime = windowless::WindowlessRuntime;

#[cfg(not(any(feature = "desktop", feature = "windowless")))]
compile_error!("choose the feature `desktop` or `windowless`");

pub type AppHandle<R = AppRuntime> = tauri::AppHandle<R>;
