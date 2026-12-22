//! The path of the `agentic-cli-mock` executable, for the tests that launch it.

use std::path::{Path, PathBuf};

/// ACM-FR-02: the mock is its own crate with its own `target/`, so
/// `CARGO_BIN_EXE_` cannot reach it.
///
/// This function does not build it. Each test is its own process, so many tests
/// would each start a build and wait for one lock. The nextest setup script in
/// `.config/nextest.toml` builds it one time before these tests (TLR-FR-GDWK).
pub(crate) fn mock_binary() -> PathBuf {
    let binary = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the repository root")
        .join("tools/agentic-cli-mock/target/debug")
        .join(format!("agentic-cli-mock{}", std::env::consts::EXE_SUFFIX));
    assert!(
        binary.exists(),
        "agentic-cli-mock is not at {}. `cargo nextest run --profile ci` builds it; \
         without nextest, build it with \
         `cargo build --manifest-path tools/agentic-cli-mock/Cargo.toml`",
        binary.display()
    );
    binary
}
