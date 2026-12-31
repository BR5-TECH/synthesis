//! The files of a remote task: which project files can go out (RDG-FR-CNAY,
//! RDG-FR-PMUZ, RDG-FR-EKQR), and where the returned files are kept
//! (RDG-FR-PIKV, RDG-FR-WNXJ).

use std::path::{Component, Path, PathBuf};

use base64::Engine;

use crate::delegation::remote::{RemoteFile, SentFile};
use crate::fs::{EntryKind, FsError, RootFs};

pub const MAX_SENT_FILES: usize = 10;
pub const MAX_SENT_BYTES: u64 = 5 * 1024 * 1024;
pub const MAX_RETURNED_FILES: usize = 20;
pub const MAX_RETURNED_BYTES: u64 = 25 * 1024 * 1024;
/// RDG-FR-BZOE: the text of returned text files in a result.
const MAX_TEXT_OF_FILE: usize = 20_000;
const MAX_TEXT_OF_FILES: usize = 40_000;

/// One file that goes with a message. The bytes are read once (RDG-FR-EKQR).
#[derive(Clone, Debug)]
pub struct Outbound {
    pub path: String,
    pub media_type: String,
    pub bytes: Vec<u8>,
}

impl Outbound {
    pub fn record(&self) -> SentFile {
        SentFile { path: self.path.clone(), size: self.bytes.len() as u64 }
    }

    /// The `raw` part of A2A 1.0.
    pub fn part(&self) -> serde_json::Value {
        let name = self.path.rsplit('/').next().unwrap_or(&self.path);
        serde_json::json!({
            "raw": base64::engine::general_purpose::STANDARD.encode(&self.bytes),
            "filename": name,
            "mediaType": self.media_type,
        })
    }
}

/// The media type of a file name, by its extension.
pub fn media_type_of(name: &str) -> &'static str {
    let extension = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
    match extension.as_deref() {
        Some("txt" | "log") => "text/plain",
        Some("md" | "markdown") => "text/markdown",
        Some("html" | "htm") => "text/html",
        Some("css") => "text/css",
        Some("csv") => "text/csv",
        Some("json") => "application/json",
        Some("yaml" | "yml") => "application/yaml",
        Some("toml") => "application/toml",
        Some("xml") => "application/xml",
        Some("pdf") => "application/pdf",
        Some("zip") => "application/zip",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("svg") => "image/svg+xml",
        Some("mp3") => "audio/mpeg",
        Some("wav") => "audio/wav",
        Some("mp4") => "video/mp4",
        Some("docx") => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        Some("xlsx") => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        Some("pptx") => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        _ => "application/octet-stream",
    }
}

/// Whether one of `modes` takes `media_type`. A mode can be `type/*` or `*/*`.
pub fn accepts(modes: &[String], media_type: &str) -> bool {
    let kind = media_type.split('/').next().unwrap_or_default();
    modes.iter().any(|mode| {
        let mode = mode.split(';').next().unwrap_or_default().trim().to_ascii_lowercase();
        mode == "*/*" || mode == media_type || mode.strip_suffix("/*") == Some(kind)
    })
}

fn is_text(bytes: &[u8]) -> bool {
    !bytes.contains(&0) && std::str::from_utf8(bytes).is_ok()
}

/// The plain relative parts of a path of the project, or why it is refused.
pub(crate) fn plain_relative(path: &str) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for component in Path::new(path).components() {
        match component {
            Component::Normal(name) if !name.eq_ignore_ascii_case(".git") => out.push(name),
            Component::CurDir => {}
            _ => return None,
        }
    }
    (!out.as_os_str().is_empty()).then_some(out)
}

/// Whether git ignores `relative` of `root`. A tracked file is not ignored. A
/// repository that does not open refuses each file.
pub(crate) fn is_ignored(root: &Path, relative: &Path) -> bool {
    let Ok(repo) = crate::changes::open_repo(root) else { return true };
    let prefix = crate::changes::project_prefix(&repo, root);
    let path = Path::new(&prefix).join(relative);
    let tracked = repo.index().is_ok_and(|index| index.get_path(&path, 0).is_some());
    !tracked && repo.is_path_ignored(&path).unwrap_or(true)
}

/// RDG-FR-CNAY, RDG-FR-PMUZ: read the selected files of the worktree `root` for
/// an agent that accepts `modes`. The error names the path and the rule, and
/// goes back to the agent.
pub fn select(root: &RootFs, paths: &[String], modes: &[String]) -> Result<Vec<Outbound>, String> {
    if paths.len() > MAX_SENT_FILES {
        return Err(format!("files: at most {MAX_SENT_FILES} files go with one message"));
    }
    let access = root.access();
    let root_resolved = access
        .resolve_target(root.path())
        .map_err(|_| "files: the project folder could not be read".to_string())?;
    let mut selected: Vec<Outbound> = Vec::new();
    let mut total = 0u64;
    for path in paths {
        let refused = |why: &str| format!("files: {path}: {why}");
        let relative =
            plain_relative(path).ok_or_else(|| refused("give a path of a file of the project"))?;
        let target = access
            .resolve_target(root.path().join(&relative))
            .map_err(|_| refused("the path leaves the project"))?;
        let resolved = target
            .strip_prefix(&root_resolved)
            .ok()
            .and_then(|p| plain_relative(&p.to_string_lossy()))
            .ok_or_else(|| refused("the path leaves the project"))?;
        let info = access.file_info(&target).map_err(|_| refused("there is no such file"))?;
        if info.kind != EntryKind::File {
            return Err(refused("it is not a file"));
        }
        if is_ignored(root.path(), &relative) || is_ignored(root.path(), &resolved) {
            return Err(refused("git ignores the file, so it is not sent"));
        }
        let left = MAX_SENT_BYTES - total;
        if info.size > left {
            return Err(refused("the files of one message are at most 5 MiB together"));
        }
        let bytes = access.read_regular_bytes(&target, left).map_err(|error| match error {
            FsError::NotFound { .. } => refused("there is no such file"),
            _ => refused("the file could not be read"),
        })?;
        total += bytes.len() as u64;
        let name = relative.to_string_lossy().replace('\\', "/");
        let mut media_type = media_type_of(&name);
        if !accepts(modes, media_type) {
            if !(is_text(&bytes) && accepts(modes, "text/plain")) {
                return Err(refused(&format!("the agent does not accept {media_type}")));
            }
            media_type = "text/plain";
        }
        selected.push(Outbound { path: name, media_type: media_type.to_string(), bytes });
    }
    Ok(selected)
}

/// RDG-FR-WNXJ: a returned file name as a plain file name.
pub fn plain_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let cleaned: String = last
        .chars()
        .filter(|c| !c.is_control())
        .map(|c| if "<>:\"|?*".contains(c) { '_' } else { c })
        .collect();
    let trimmed = cleaned.trim_matches(|c: char| c == '.' || c.is_whitespace());
    let short: String = trimmed.chars().take(120).collect();
    if short.is_empty() {
        "file".to_string()
    } else {
        short
    }
}

/// Where the bytes of one returned file are, in the machine store.
pub fn kept_path(discussion_id: &str, task_id: &str, file_id: &str) -> PathBuf {
    crate::delegation::record::files_folder_of(discussion_id).join(task_id).join(file_id)
}

/// RDG-FR-BZOE: the text of each returned text file, under its name.
pub fn text_of_files(
    store: &RootFs,
    discussion_id: &str,
    task_id: &str,
    files: &[RemoteFile],
) -> String {
    let mut out = String::new();
    let mut left = MAX_TEXT_OF_FILES;
    for file in files.iter().filter(|f| f.host.is_none()) {
        let path = kept_path(discussion_id, task_id, &file.id);
        let Ok(bytes) = store.read_bytes(path) else { continue };
        if left == 0 || !is_text(&bytes) {
            continue;
        }
        let text = String::from_utf8_lossy(&bytes);
        let limit = MAX_TEXT_OF_FILE.min(left);
        let kept: String = text.chars().take(limit).collect();
        left -= kept.chars().count();
        let cut = if kept.len() < text.len() { "\n[The file was cut here.]" } else { "" };
        out.push_str(&format!("\n\nFile {}:\n{kept}{cut}", file.name));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // RDG-FR-PMUZ, RDG-FR-WNXJ: what a mode takes, and the plain name of a
    // returned file.
    #[test]
    fn modes_match_and_names_are_plain() {
        for (modes, media_type, expected) in [
            (&["application/pdf"][..], "application/pdf", true),
            (&["image/*"], "image/png", true),
            (&["*/*"], "video/mp4", true),
            (&["text/plain; charset=utf-8"], "text/plain", true),
            (&["text/plain"], "text/markdown", false),
            (&[], "text/plain", false),
        ] {
            let modes: Vec<String> = modes.iter().map(|m| m.to_string()).collect();
            assert_eq!(accepts(&modes, media_type), expected, "{modes:?} {media_type}");
        }
        for (given, expected) in [
            ("../../etc/passwd", "passwd"),
            ("..\\x\\a.txt", "a.txt"),
            (".env", "env"),
            ("a:b?.md", "a_b_.md"),
            ("..", "file"),
            ("", "file"),
        ] {
            assert_eq!(plain_name(given), expected, "{given}");
        }
    }

    // RDG-FR-CNAY, RDG-FR-PMUZ: only a file of the worktree that git does not
    // ignore and that the agent accepts is read.
    #[test]
    fn only_project_files_that_git_takes_are_selected() {
        let dir = tempfile::tempdir().unwrap();
        git2::Repository::init(dir.path()).unwrap();
        let root = RootFs::for_root(dir.path());
        root.write_text_atomic(".gitignore", "secret.env\nbuild/\n").unwrap();
        root.write_text_atomic("notes.md", "hello").unwrap();
        root.write_text_atomic("secret.env", "KEY=1").unwrap();
        root.write_text_atomic("build/out.txt", "x").unwrap();
        root.write_bytes_atomic("logo.png", &[0, 1, 2]).unwrap();
        let text = vec!["text/plain".to_string()];

        let selected = select(&root, &["./notes.md".to_string()], &text).unwrap();
        assert_eq!(selected[0].path, "notes.md");
        assert_eq!(selected[0].media_type, "text/plain");

        for path in [
            "secret.env",
            "build/out.txt",
            "build",
            "../x",
            "/etc/hosts",
            ".git/config",
            "no.md",
            "logo.png",
        ] {
            let refused = select(&root, &[path.to_string()], &text);
            assert!(refused.is_err(), "{path}");
        }
        #[cfg(unix)]
        {
            let outside = tempfile::tempdir().unwrap();
            std::fs::write(outside.path().join("o.txt"), "o").unwrap();
            std::os::unix::fs::symlink(outside.path().join("o.txt"), dir.path().join("out.txt"))
                .unwrap();
            std::os::unix::fs::symlink(dir.path().join("secret.env"), dir.path().join("in.txt"))
                .unwrap();
            for path in ["out.txt", "in.txt"] {
                assert!(select(&root, &[path.to_string()], &text).is_err(), "{path}");
            }
        }
    }
}
