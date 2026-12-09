//! PST-FR-PXEJ: whether paths exist in the active worktree.
//!
//! The tab strip asks this when it restores (`../ui/TAB-tabs.md`
//! TAB-FR-MDKC), so a tab whose file is gone is dropped rather than shown on
//! nothing. It reads metadata alone: no file content, and no write.

use crate::fs::RootFs;
use crate::project::ProjectState;

/// PST-FR-PXEJ: one answer per path, in the order given.
pub(crate) fn check_paths_exist_in(root: &RootFs, paths: &[String]) -> Vec<bool> {
    paths.iter().map(|path| path_exists(root, path)).collect()
}

/// An empty path, or one that escapes the root (FSA-FR-10), answers `false`.
fn path_exists(root: &RootFs, rel: &str) -> bool {
    if rel.trim().is_empty() {
        return false;
    }
    match crate::fs::resolve_under(root.path(), rel) {
        Ok(abs) => root.file_info(abs).is_ok(),
        Err(_) => false,
    }
}

/// PST-FR-PXEJ: `"check paths exist (paths)"`. With no project open it is a
/// typed error.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn check_paths_exist(
    paths: Vec<String>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<Vec<bool>, String> {
    let root = project.require_root()?;
    Ok(check_paths_exist_in(&root, &paths))
}

#[cfg(test)]
mod tests {
    use super::*;

    // PST-FR-PXEJ: a file and a folder exist, a missing path does not, and the
    // answers keep the order of the request.
    #[test]
    fn answers_each_path_in_order() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("docs")).unwrap();
        std::fs::write(dir.path().join("docs/a.md"), "# A").unwrap();
        let root = RootFs::for_root(dir.path());
        let paths = vec!["docs/missing.md".to_string(), "docs/a.md".into(), "docs".into()];
        assert_eq!(check_paths_exist_in(&root, &paths), vec![false, true, true]);
    }

    // PST-FR-PXEJ: an empty path and a path that escapes the root answer
    // `false`, even where the escaped target exists.
    #[test]
    fn empty_and_escaping_paths_answer_false() {
        let outer = tempfile::tempdir().unwrap();
        std::fs::write(outer.path().join("secret.txt"), "x").unwrap();
        let inner = outer.path().join("project");
        std::fs::create_dir_all(&inner).unwrap();
        let root = RootFs::for_root(&inner);
        let paths = vec!["".to_string(), "  ".into(), "../secret.txt".into()];
        assert_eq!(check_paths_exist_in(&root, &paths), vec![false, false, false]);
    }

    // PST-FR-PXEJ: an empty request answers an empty list.
    #[test]
    fn an_empty_request_answers_nothing() {
        let dir = tempfile::tempdir().unwrap();
        assert!(check_paths_exist_in(&RootFs::for_root(dir.path()), &[]).is_empty());
    }
}
