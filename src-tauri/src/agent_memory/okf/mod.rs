//! `OKF-okf-exchange.md`: the memory as a file in the Open Knowledge Format 0.3, and
//! back. The rules of the memory know nothing of this format. `document` is one entry as
//! one Markdown file, `bundle` is the file or the folder that holds them, and `commands`
//! is the contract surface.

mod actors;
mod bundle;
pub mod commands;
mod document;
mod reading;

#[cfg(test)]
mod tests;

pub use bundle::{read_bundle, write_bundle, Bundle};

/// OKF-FR-PFJW.
const VERSION: &str = "0.3";
/// OKF-FR-SALT, OKF-FR-IQCV: the keys of this application.
const OWN_KEYS: &str = "x-synthesis-";

/// Why a bundle can not be read or written. The code is the one of the contract surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BundleError {
    Unreadable,
    Empty,
    Unsafe,
    TooLarge,
    Changed,
    InvalidDestination,
    WriteFailed,
}

impl BundleError {
    pub fn code(self) -> &'static str {
        match self {
            BundleError::Unreadable => "bundle_unreadable",
            BundleError::Empty => "bundle_empty",
            BundleError::Unsafe => "bundle_unsafe",
            BundleError::TooLarge => "bundle_too_large",
            BundleError::Changed => "bundle_changed",
            BundleError::InvalidDestination => "invalid_destination",
            BundleError::WriteFailed => "write_failed",
        }
    }
}
