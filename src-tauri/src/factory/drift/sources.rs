//! The files that a drift check reads, for the application. In the area `built`
//! (DRF-FR-TYFD): the tree of the pinned commit, and the texts of the HLD files as they
//! were copied into the checkout. In the area `design` (DRF-FR-AUSK): the files of the
//! active worktree, which the default agent reads.
//!
//! The agent can write into the checkout, so the application never proves an
//! answer against the files there. A path is looked up in the tree of the
//! commit alone, so no path that an agent answers can leave the project.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use git2::{ObjectType, Oid, Repository};

use super::text::Normalized;
use crate::factory::FactoryError;
use crate::fs::RootFs;

/// A larger file is no text that a difference quotes.
const MAX_FILE: usize = 4 * 1024 * 1024;

pub struct Sources {
    pub(super) repo: Repository,
    pub(super) commit: Oid,
    /// The folder of the project in the repository, with a final `/`, or empty.
    prefix: String,
    /// The HLD files by their project path.
    hld: BTreeMap<String, String>,
    /// The active worktree, for the area `design`.
    worktree: Option<RootFs>,
    normalized: RefCell<BTreeMap<String, Option<Rc<Normalized>>>>,
}

/// A project path of an answer in its plain form, or `None` for a path that is
/// absolute or leaves the project.
pub fn clean_path(path: &str) -> Option<String> {
    let path = path.trim().trim_end_matches('/');
    let path = path.strip_prefix("./").unwrap_or(path);
    let plain = !path.is_empty()
        && !path.starts_with('/')
        && !path.contains(['\\', '\0'])
        && path.split('/').all(|part| !matches!(part, "" | "." | ".." | ".git"));
    plain.then(|| path.to_string())
}

/// The text of the blob at `path` in `tree`, with its id. `None` for a folder, a
/// link, and a file that is no text.
pub(super) fn blob_text(
    repo: &Repository,
    tree: &git2::Tree<'_>,
    path: &str,
) -> Option<(Oid, String)> {
    let entry = tree.get_path(std::path::Path::new(path)).ok()?;
    if entry.kind() != Some(ObjectType::Blob) || entry.filemode() == i32::from(git2::FileMode::Link)
    {
        return None;
    }
    let blob = repo.find_blob(entry.id()).ok()?;
    if blob.size() > MAX_FILE {
        return None;
    }
    String::from_utf8(blob.content().to_vec()).ok().map(|text| (entry.id(), text))
}

/// HLI-FR-MNWL: the HLD files of the active worktree, by their project path.
pub fn hld_texts(root: &RootFs) -> Result<BTreeMap<String, String>, FactoryError> {
    let record = crate::factory::settings::read_record(root)?;
    let paths = crate::factory::hld::index::hld_paths(root, &record);
    let text = |path: String| root.read_text(&path).ok().map(|text| (path, text));
    Ok(paths.iter().filter_map(|path| clean_path(path)).filter_map(text).collect())
}

impl Sources {
    /// `offset` is where the project stands in its repository.
    pub fn new(
        repo: Repository,
        commit: Oid,
        offset: &std::path::Path,
        hld: BTreeMap<String, String>,
    ) -> Self {
        let offset = offset.to_string_lossy().replace('\\', "/");
        let offset = offset.trim_matches('/');
        let prefix = if offset.is_empty() { String::new() } else { format!("{offset}/") };
        Self { repo, commit, prefix, hld, worktree: None, normalized: RefCell::default() }
    }

    /// The same, with each text from the active worktree. Its agent stands in the project
    /// folder, and not at the root of a checkout.
    pub fn in_worktree(self, worktree: RootFs) -> Self {
        Self { worktree: Some(worktree), ..self }
    }

    /// The commit that the history is read from.
    pub fn head(&self) -> String {
        self.commit.to_string()
    }

    /// The path of a project file as the agent sees it, from the root of the
    /// checkout.
    pub fn agent_path(&self, path: &str) -> String {
        format!("{}{path}", self.prefix)
    }

    /// The project path of a path that the agent answered.
    pub fn project_path(&self, path: &str) -> Option<String> {
        let path = clean_path(path)?;
        match self.prefix.is_empty() || self.worktree.is_some() {
            true => Some(path),
            false => path.strip_prefix(&self.prefix).map(str::to_string),
        }
    }

    pub fn is_hld(&self, path: &str) -> bool {
        self.hld.contains_key(path)
    }

    pub fn hld_files(&self) -> impl Iterator<Item = (&String, &String)> {
        self.hld.iter()
    }

    fn tree(&self) -> Option<git2::Tree<'_>> {
        self.repo.find_commit(self.commit).ok()?.tree().ok()
    }

    /// The text of a project file.
    pub fn text(&self, path: &str) -> Option<String> {
        if let Some(text) = self.hld.get(path) {
            return Some(text.clone());
        }
        if let Some(worktree) = &self.worktree {
            return worktree.read_text(path).ok();
        }
        blob_text(&self.repo, &self.tree()?, &self.agent_path(path)).map(|(_, text)| text)
    }

    /// DRF-FR-EUAP: whether a file or a folder stands at the path.
    pub fn exists(&self, path: &str) -> bool {
        if let Some(worktree) = &self.worktree {
            return worktree.file_info(path).is_ok();
        }
        self.is_hld(path)
            || self.tree().is_some_and(|tree| {
                tree.get_path(std::path::Path::new(&self.agent_path(path))).is_ok()
            })
    }

    /// DRF-FR-ZHQV: the 1-based line where a quote starts in its file.
    pub fn line_of(&self, path: &str, quote: &str) -> Option<usize> {
        let mut held = self.normalized.borrow_mut();
        let text = held
            .entry(path.to_string())
            .or_insert_with(|| self.text(path).map(|text| Rc::new(Normalized::of(&text))))
            .clone()?;
        text.line_of(quote)
    }
}
