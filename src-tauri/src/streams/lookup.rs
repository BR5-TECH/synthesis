//! Which stream owns a branch or a working copy (WKS-FR-HLYM, WTC-FR-RDVK,
//! GTC-FR-JOWX).
//!
//! The Git panel and the worktree removal read the stream store through these,
//! so the question "is this a stream's" has one answer for every caller.

use super::*;

/// WKS-FR-HLYM: the stream whose branch is `branch`, if one exists.
///
/// A stream whose working copy has gone still owns its branch, so the answer
/// does not depend on a worktree being present.
pub fn stream_on_branch<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    branch: &str,
) -> Option<WorkStream> {
    let store = store_for(app)?;
    let fs = access_for(app)?;
    let key = project_key_of(app);
    store::list_streams(&fs, &store, &key).into_iter().find(|stream| stream.branch == branch)
}

/// WTC-FR-RDVK: the stream whose working copy is the directory at `path`, if
/// one exists.
///
/// Both sides are compared in resolved form, because a worktree listing reports
/// resolved paths and a stream's record holds the path it was created at.
pub fn stream_at_path<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    path: &Path,
) -> Option<WorkStream> {
    let store = store_for(app)?;
    let fs = access_for(app)?;
    let key = project_key_of(app);
    let wanted = crate::changes::canonicalize_lenient(path);
    store::list_streams(&fs, &store, &key)
        .into_iter()
        .find(|stream| crate::changes::canonicalize_lenient(&stream.worktree()) == wanted)
}

/// OSM-FR-MFVN: the live stream of the project with this id, if one exists.
pub fn stream_by_id<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    stream_id: &str,
) -> Option<WorkStream> {
    let store = store_for(app)?;
    let fs = access_for(app)?;
    let key = project_key_of(app);
    store::list_streams(&fs, &store, &key).into_iter().find(|stream| stream.id == stream_id)
}

/// WKS-FR-SGCM, OSI-FR-QELX: every live stream of the open project, in the
/// order of their ids.
pub fn live_streams<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Vec<WorkStream> {
    let (Some(store), Some(fs)) = (store_for(app), access_for(app)) else {
        return Vec::new();
    };
    let key = project_key_of(app);
    store::list_streams(&fs, &store, &key)
}

/// PMV-FR-OMFV: every stream of the project with this key. The project can be
/// closed.
pub(crate) fn streams_of(fs: &fsa::FsAccess, store: &StreamStore, key: &str) -> Vec<WorkStream> {
    store::list_streams(fs, store, key)
}

/// PMV-FR-VTYE: an id for a second copy of a stream.
pub(crate) fn fresh_id() -> String {
    store::new_stream_id()
}

/// PMV-FR-CQNT: the uncommitted paths of a worktree.
pub(crate) use super::git::uncommitted_paths;

/// PMV-FR-MUGP: the worktree that has `branch` checked out, if one does.
pub(crate) fn worktree_with(main: &git2::Repository, branch: &str) -> Option<git2::Repository> {
    git::worktree_holding(main, branch)
}
