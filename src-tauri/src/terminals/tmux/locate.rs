//! TRS-FR-OMYR: where tmux is, and whether it is usable.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::runner::{run_bounded, RealClients, RealTmux};
use super::{Tmux, TmuxSource, SOCKET};
use crate::host_program::login_path;

/// TRS-FR-OMYR: the oldest usable version.
pub const MIN_VERSION: (u32, u32) = (3, 2);

/// TRS-FR-OMYR: the version that `tmux -V` reports, as major and minor.
/// `tmux 3.2a`, `tmux next-3.4`, and `tmux 3.4` all parse.
pub fn parse_version(text: &str) -> Option<(u32, u32)> {
    let word = text.trim().strip_prefix("tmux ")?.trim();
    let word = word.strip_prefix("next-").unwrap_or(word);
    let mut parts = word.splitn(2, '.');
    let major: u32 = parts.next()?.parse().ok()?;
    let minor: String = parts.next()?.chars().take_while(|c| c.is_ascii_digit()).collect();
    Some((major, minor.parse().ok()?))
}

/// TRS-FR-OMYR: whether the output of `tmux -V` names a usable version. A
/// build from the main branch (`tmux master`) is newer than every release.
pub fn version_usable(text: &str) -> bool {
    if text.trim() == "tmux master" {
        return true;
    }
    parse_version(text).is_some_and(|version| version >= MIN_VERSION)
}

/// TRS-FR-OMYR: the directories to search, the login shell's `PATH` first.
pub fn search_directories(
    login_path: Option<&str>,
    inherited_path: Option<&str>,
    home: Option<&Path>,
) -> Vec<PathBuf> {
    let joined = [login_path, inherited_path].into_iter().flatten().collect::<Vec<_>>().join(":");
    let mut dirs = crate::agentic::detection_directories(Some(&joined), home);
    let mut seen = std::collections::HashSet::new();
    dirs.retain(|d| seen.insert(d.clone()));
    dirs
}

/// TRS-FR-OMYR: the tmux executable, or `None` where none is found.
pub fn find_tmux() -> Option<String> {
    let inherited = std::env::var("PATH").ok();
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let dirs = search_directories(login_path(), inherited.as_deref(), home.as_deref());
    crate::agentic::detect_in(&dirs, &["tmux"], &crate::agentic::RealFileProbe)
}

/// The tmux of this machine, checked at each call (TRS-FR-OMYR).
pub struct HostTmux;

/// TRS-FR-OMYR: what `tmux -V` of `program` reports, or `None` where it
/// does not answer.
pub fn read_version(program: &str) -> Option<String> {
    let mut version = std::process::Command::new(program);
    version.arg("-V");
    run_bounded(version, super::runner::CALL_TIMEOUT).ok()
}

impl TmuxSource for HostTmux {
    fn describe(&self) -> super::TmuxFacts {
        let path = find_tmux();
        let version = path.as_deref().and_then(read_version).map(|v| v.trim().to_string());
        let usable = match (&path, &version) {
            (None, _) => Err("tmux_not_found"),
            (Some(_), None) => Err("tmux_version_unreadable"),
            (Some(_), Some(v)) if !version_usable(v) => Err("tmux_too_old"),
            _ => Ok(()),
        };
        super::TmuxFacts { path, version, usable }
    }

    fn probe(&self) -> Result<Arc<Tmux>, &'static str> {
        let program = find_tmux().ok_or("tmux_not_found")?;
        let text = read_version(&program).ok_or("tmux_version_unreadable")?;
        if !version_usable(&text) {
            return Err("tmux_too_old");
        }
        Ok(Arc::new(Tmux {
            runner: Arc::new(RealTmux { program: program.clone(), socket: SOCKET.into() }),
            clients: Arc::new(RealClients { program, socket: SOCKET.into() }),
            agent: super::agent::host_agent(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // TRS-FR-OMYR: 3.2 and later are usable; 3.1 and text that is not a
    // version are not.
    #[test]
    fn reads_the_version() {
        assert_eq!(parse_version("tmux 3.2a\n"), Some((3, 2)));
        assert_eq!(parse_version("tmux next-3.4"), Some((3, 4)));
        assert_eq!(parse_version("tmux 3.10"), Some((3, 10)));
        assert!(version_usable("tmux 3.2"));
        assert!(version_usable("tmux 3.2a"));
        assert!(version_usable("tmux 4.0"));
        assert!(version_usable("tmux master"));
        assert!(!version_usable("tmux 3.1c"));
        assert!(!version_usable("tmux 2.9"));
        assert!(!version_usable("screen 4.0"));
        assert!(!version_usable(""));
    }

    // TRS-FR-OMYR: the login PATH comes first, then the inherited PATH, then
    // the conventional directories, each once.
    #[test]
    fn searches_the_login_path_first() {
        let dirs = search_directories(Some("/login/bin:/usr/bin"), Some("/usr/bin:/app/bin"), None);
        let names: Vec<String> = dirs.iter().map(|d| d.to_string_lossy().into_owned()).collect();
        assert_eq!(names[0], "/login/bin");
        assert!(names.contains(&"/app/bin".to_string()));
        assert!(names.contains(&"/opt/homebrew/bin".to_string()));
        assert_eq!(names.iter().filter(|n| *n == "/usr/bin").count(), 1);
    }
}
