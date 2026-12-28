//! A new project (PST-FR-02, PST-FR-03, PST-FR-04, RNV-FR-NFLD).
//!
//! A standalone project is a new folder with a Git repository of its own. A
//! co-located project is a folder that is there, and nothing in it changes. The
//! open makes what the project needs in `.synthesis/` and on the `synthesis`
//! branch.

use std::path::{Path, PathBuf};

use git2::{Repository, RepositoryInitOptions};

use super::CreateMode;
use crate::synthesis_store::repo;

/// PST-FR-04.
pub const ERR_ALREADY_A_PROJECT: &str = "already a project";

/// PST-FR-GJTW: the name of the folder is the name of the project, so it must be
/// one plain part of a path on each system.
fn is_plain(name: &str) -> bool {
    let bad = |c: char| c.is_control() || r#"<>:"/\|?*"#.contains(c);
    !name.is_empty() && !name.starts_with('.') && !name.ends_with('.') && !name.contains(bad)
}

/// PST-FR-04: whether Synthesis worked in this folder or in its repository
/// before.
fn is_project(folder: &Path) -> bool {
    let own = folder.join(".synthesis");
    if ["project.toml", "store.toml"].iter().any(|file| crate::fs::probe_exists(&own.join(file))) {
        return true;
    }
    let Ok(repository) = Repository::discover(folder) else { return false };
    repo::local_tip(&repository).is_some()
        || crate::changes::primary_remote_name(&repository)
            .is_some_and(|remote| repo::remote_tip(&repository, &remote).is_some())
}

fn already(folder: &Path) -> String {
    format!("{} is {ERR_ALREADY_A_PROJECT}. Open it.", folder.display())
}

/// PST-FR-02, PST-FR-03: the folder of the new project.
pub(super) fn make(name: &str, mode: CreateMode, target: &str) -> Result<PathBuf, String> {
    let target = target.trim();
    if target.is_empty() {
        return Err("Select a folder.".into());
    }
    match mode {
        CreateMode::Standalone => standalone(Path::new(target), name),
        CreateMode::Colocated => colocated(Path::new(target)),
    }
}

fn colocated(folder: &Path) -> Result<PathBuf, String> {
    if !folder.is_absolute() || !crate::fs::probe_is_dir(folder) {
        return Err("Select a folder that is there.".into());
    }
    if is_project(folder) {
        return Err(already(folder));
    }
    Ok(folder.to_path_buf())
}

/// PST-FR-02: make the folder `name` in `parent`, with a Git repository and its
/// first commit. A failure leaves nothing behind.
pub fn standalone(parent: &Path, name: &str) -> Result<PathBuf, String> {
    let name = name.trim();
    if !is_plain(name) {
        return Err("Enter a name that can be the name of a folder.".into());
    }
    if !parent.is_absolute() || !crate::fs::probe_is_dir(parent) {
        return Err("Select a folder that is there.".into());
    }
    let folder = parent.join(name);
    let is_there = crate::fs::probe_exists(&folder);
    if is_there && is_project(&folder) {
        return Err(already(&folder));
    }
    // PST-FR-RLQO: a repository in a repository is no part of the outer one.
    if parent.ancestors().any(|above| crate::fs::probe_exists(&above.join(".git"))) {
        return Err("Select a folder outside a Git repository.".into());
    }
    if is_there {
        return Err(format!(
            "{} is there already. Open it, or use another name.",
            folder.display()
        ));
    }
    crate::fs::make_folder(&folder).map_err(|error| format!("The folder was not made. {error}"))?;
    if let Err(error) = start_repository(&folder) {
        remove_new_folder(&folder);
        return Err(format!("The Git repository was not made. {}", error.message()));
    }
    Ok(folder)
}

/// The `synthesis` branch needs a repository that has a commit
/// (SBS-FR-KPQW), so the first one is made here. It holds no file.
fn start_repository(folder: &Path) -> Result<(), git2::Error> {
    let mut options = RepositoryInitOptions::new();
    let branch = git2::Config::open_default()
        .and_then(|mut config| config.snapshot()?.get_string("init.defaultBranch"))
        .ok()
        .filter(|branch| git2::Branch::name_is_valid(branch).unwrap_or(false))
        .unwrap_or_else(|| "main".to_string());
    options.initial_head(&branch).no_reinit(true);
    let repository = Repository::init_opts(folder, &options)?;
    let signature =
        repo::signature_of(&repository).map_err(|error| git2::Error::from_str(&error))?;
    let tree = repository.find_tree(repository.treebuilder(None)?.write()?)?;
    repository.commit(Some("HEAD"), &signature, &signature, "Start the project", &tree, &[])?;
    Ok(())
}

/// Remove a folder that this application just made in a folder of the user.
pub(crate) fn remove_new_folder(folder: &Path) {
    let Some(parent) = folder.parent() else { return };
    if !crate::fs::probe_exists(folder) {
        return;
    }
    let removed = crate::fs::FsAccess::builder()
        .author_root(parent)
        .build()
        .map_err(|_| "roots")
        .and_then(|fs| fs.delete_author_tree(folder).map_err(|_| "delete"));
    if let Err(step) = removed {
        crate::logging::log_warn(
            &crate::logging::Unpublished,
            &crate::logging::BUFFER,
            &[crate::logging::Domain::Backend],
            "a new folder that failed could not be removed",
            crate::log_fields! { "step" => step },
        );
    }
}
