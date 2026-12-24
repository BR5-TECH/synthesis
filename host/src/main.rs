//! The program of the environment service (`RNV-remote-environments.md`).

fn main() {
    // TRS-FR-EPDW: the tmux server of the persistent terminals is this program,
    // started again with an argument of its own.
    #[cfg(unix)]
    if let Some(code) = synthesis_lib::tmux_server_main() {
        std::process::exit(code);
    }
    #[cfg(target_os = "macos")]
    if let Some(code) = synthesis_lib::catalog_guard_main() {
        std::process::exit(code);
    }
    std::process::exit(synthesis_lib::environment::service::main());
}
