use std::path::{Path, PathBuf};

fn main() {
    embed_builtin_skills();
    name_the_build();
    println!("cargo:rustc-check-cfg=cfg(has_microsandbox)");
    let target = |part: &str| std::env::var(format!("CARGO_CFG_TARGET_{part}")).unwrap_or_default();
    // EAC-FR-HMBJ: the same condition as the dependency in `Cargo.toml`.
    if target("OS") == "linux" || (target("OS") == "macos" && target("ARCH") == "aarch64") {
        println!("cargo:rustc-cfg=has_microsandbox");
    }
    // RNB-FR-FEAT: the service has no window, so it has no capability file, no
    // icon, and no bundle to check.
    if std::env::var_os("CARGO_FEATURE_DESKTOP").is_some() {
        tauri_build::build();
    } else {
        println!("cargo:rustc-check-cfg=cfg(desktop)");
        println!("cargo:rustc-check-cfg=cfg(mobile)");
        println!("cargo:rustc-cfg=desktop");
    }
}

/// RNB-FR-BLID: the id of this build, made from the files that it is built of,
/// and the time of the last commit, which orders two builds.
fn name_the_build() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let root = manifest.join("..");
    let mut files: Vec<(String, PathBuf)> = Vec::new();
    for part in ["src-tauri/src", "src-tauri/Cargo.lock", "resources", "host/src"] {
        let path = root.join(part);
        println!("cargo:rerun-if-changed={}", path.display());
        if path.is_file() {
            files.push((part.to_string(), path));
        } else if path.is_dir() {
            every_file(&path, part, &mut files);
        }
    }
    files.sort();
    // Two hashes of 64 bits with different starts. The id tells two builds
    // apart and proves nothing about who made them.
    let mut halves = [0xcbf2_9ce4_8422_2325_u64, 0x9e37_79b9_7f4a_7c15];
    let mut take = |bytes: &[u8]| {
        for half in &mut halves {
            for byte in bytes {
                *half = (*half ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
            }
        }
    };
    for (name, path) in &files {
        take(name.as_bytes());
        // A checkout can change the line ends on Windows.
        let bytes = std::fs::read(path).unwrap_or_default();
        take(&bytes.iter().copied().filter(|byte| *byte != b'\r').collect::<Vec<_>>());
    }
    println!("cargo:rustc-env=SYNTHESIS_BUILD_ID={:016x}{:016x}", halves[0], halves[1]);
    let committed = std::env::var("SYNTHESIS_BUILD_TIME").ok().or_else(|| {
        let mut git = std::process::Command::new("git");
        git.args(["log", "-1", "--format=%ct"]).current_dir(&root);
        let answer = git.output().ok().filter(|answer| answer.status.success())?;
        Some(String::from_utf8_lossy(&answer.stdout).trim().to_string())
    });
    println!("cargo:rerun-if-env-changed=SYNTHESIS_BUILD_TIME");
    let committed = committed.filter(|time| time.parse::<u64>().is_ok());
    println!("cargo:rustc-env=SYNTHESIS_BUILD_TIME={}", committed.as_deref().unwrap_or("0"));
}

fn every_file(dir: &Path, name: &str, files: &mut Vec<(String, PathBuf)>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let leaf = entry.file_name().to_string_lossy().to_string();
        let (path, name) = (entry.path(), format!("{name}/{leaf}"));
        if leaf.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            every_file(&path, &name, files);
        } else {
            files.push((name, path));
        }
    }
}

/// DSL-FR-WTPA: compile every file under `resources/skills/` into the binary.
///
/// The build writes `$OUT_DIR/builtin_skills.rs`, which holds one
/// `(relative path, include_str!(absolute path))` pair for each file, sorted by
/// path. `src/skills/builtin.rs` includes it. A file that is not UTF-8 text is
/// not embedded, because a skill is read as text only.
fn embed_builtin_skills() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let root = manifest.join("..").join("resources").join("skills");
    // Cargo scans a whole folder for changes when this names a folder, so an
    // added, edited, or removed skill file starts a new build of this list.
    println!("cargo:rerun-if-changed={}", root.display());

    let mut files: Vec<(String, PathBuf)> = Vec::new();
    if root.is_dir() {
        collect(&root, &root, &mut files);
    }
    files.sort();

    let mut out = String::from("pub static BUILTIN_SKILL_FILES: &[(&str, &str)] = &[\n");
    for (rel, abs) in &files {
        out.push_str(&format!("    ({rel:?}, include_str!({:?})),\n", abs.display().to_string()));
    }
    out.push_str("];\n");

    let dest = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR")).join("builtin_skills.rs");
    std::fs::write(dest, out).expect("write the list of built-in skill files");
}

fn collect(root: &Path, dir: &Path, files: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        // DSL-FR-05 applies to the source tree too: a symbolic link is not
        // followed, so the binary holds only files that are in the repository.
        if kind.is_symlink() {
            continue;
        }
        // A hidden file, such as `.DS_Store`, is not part of a skill.
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if kind.is_dir() {
            collect(root, &path, files);
        } else if kind.is_file() {
            if std::fs::read_to_string(&path).is_err() {
                println!("cargo:warning=built-in skill file is not UTF-8 text: {}", path.display());
                continue;
            }
            let rel = path
                .strip_prefix(root)
                .expect("a file under the root")
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            let abs = path.canonicalize().unwrap_or(path);
            files.push((rel, abs));
        }
    }
}
