//! The History viewer against real repositories in temporary folders.

use git2::{Oid, Repository, Signature, Time};
use tempfile::TempDir;

use super::walk::walk_from;
use super::*;

struct Project {
    dir: TempDir,
    root: RootFs,
    clock: std::cell::Cell<i64>,
}

impl Project {
    fn new() -> Project {
        let dir = TempDir::new().unwrap();
        let repo = Repository::init(dir.path()).unwrap();
        let mut config = repo.config().unwrap();
        config.set_str("user.name", "Test").unwrap();
        config.set_str("user.email", "test@example.com").unwrap();
        let root = RootFs::for_root(dir.path());
        Project { dir, root, clock: std::cell::Cell::new(1_700_000_000) }
    }

    fn repo(&self) -> Repository {
        Repository::open(self.dir.path()).unwrap()
    }

    fn write(&self, path: &str, text: &str) {
        let full = self.dir.path().join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, text).unwrap();
    }

    fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.dir.path().join(path)).unwrap()
    }

    fn stage(&self, path: &str) {
        let repo = self.repo();
        let mut index = repo.index().unwrap();
        index.add_path(std::path::Path::new(path)).unwrap();
        index.write().unwrap();
    }

    /// A commit on `HEAD`, one minute after the last. `None` removes the file.
    fn commit(&self, message: &str, files: &[(&str, Option<&str>)]) -> String {
        self.commit_with(message, files, &[])
    }

    fn commit_with(&self, message: &str, files: &[(&str, Option<&str>)], more: &[Oid]) -> String {
        let repo = self.repo();
        let mut index = repo.index().unwrap();
        for (path, text) in files {
            match text {
                Some(text) => {
                    self.write(path, text);
                    index.add_path(std::path::Path::new(path)).unwrap();
                }
                None => {
                    std::fs::remove_file(self.dir.path().join(path)).unwrap();
                    index.remove_path(std::path::Path::new(path)).unwrap();
                }
            }
        }
        index.write().unwrap();
        let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
        self.clock.set(self.clock.get() + 60);
        let who =
            Signature::new("Ada", "ada@example.com", &Time::new(self.clock.get(), 0)).unwrap();
        let mut parents: Vec<git2::Commit> =
            repo.head().ok().and_then(|head| head.peel_to_commit().ok()).into_iter().collect();
        parents.extend(more.iter().map(|id| repo.find_commit(*id).unwrap()));
        let parents: Vec<&git2::Commit> = parents.iter().collect();
        repo.commit(Some("HEAD"), &who, &who, message, &tree, &parents).unwrap().to_string()
    }

    fn head(&self) -> git2::Oid {
        self.repo().head().unwrap().peel_to_commit().unwrap().id()
    }

    fn rows(&self, path: &str) -> Vec<(String, String, VersionStatus)> {
        let list = list_versions_in(&self.root, path).unwrap();
        list.versions.into_iter().map(|v| (v.commit_message, v.path, v.status)).collect()
    }
}

fn row(message: &str, path: &str, status: VersionStatus) -> (String, String, VersionStatus) {
    (message.to_string(), path.to_string(), status)
}

const LONG: &str = "one\ntwo\nthree\nfour\nfive\nsix\n";

// HIS-FR-NQTE, HIS-FR-KFYR, HIS-FR-VLSO, HIS-FR-09: each change of the file is
// a version, a rename keeps the older ones, and a new commit shows at once.
#[test]
fn the_list_holds_each_change_of_the_file_and_follows_a_rename() {
    let p = Project::new();
    p.commit("add", &[("a.md", Some(LONG))]);
    p.commit("other file", &[("b.md", Some("b\n"))]);
    p.commit("change", &[("a.md", Some(&format!("{LONG}seven\n")))]);
    p.commit("move", &[("a.md", None), ("docs/a.md", Some(&format!("{LONG}seven\n")))]);
    let older = vec![
        row("move", "docs/a.md", VersionStatus::Renamed),
        row("change", "a.md", VersionStatus::Modified),
        row("add", "a.md", VersionStatus::Added),
    ];
    assert_eq!(p.rows("docs/a.md"), older);

    p.commit("remove\n\nbody", &[("docs/a.md", None)]);
    p.commit("again", &[("docs/a.md", Some("new\n"))]);
    let mut all = vec![
        row("again", "docs/a.md", VersionStatus::Added),
        row("remove", "docs/a.md", VersionStatus::Deleted),
    ];
    all.extend(older);
    assert_eq!(p.rows("docs/a.md"), all);
}

// HIS-FR-NQTE, HIS-FR-KFYR: a merge that takes the file of one side is no
// version, and the version of the side branch is in the list.
#[test]
fn a_merge_adds_no_version_of_its_own() {
    let p = Project::new();
    p.commit("add", &[("a.md", Some(LONG))]);
    let base = p.head();
    p.commit("side", &[("a.md", Some("side\n"))]);
    let side = p.head();
    let repo = p.repo();
    repo.reset(&repo.find_object(base, None).unwrap(), git2::ResetType::Hard, None).unwrap();
    p.commit("main", &[("b.md", Some("b\n"))]);
    p.commit_with("merge", &[("a.md", Some("side\n"))], &[side]);

    assert_eq!(
        p.rows("a.md"),
        vec![
            row("side", "a.md", VersionStatus::Modified),
            row("add", "a.md", VersionStatus::Added)
        ]
    );
}

// HIS-FR-KFYR, HIS-FR-MRTD: a merge can drop the newest version, so the version
// that the branch holds is not always the first one. The dropped one comes back.
#[test]
fn a_version_that_a_merge_dropped_is_not_the_present_one() {
    let p = Project::new();
    p.commit("add", &[("a.md", Some("0\n"))]);
    let base = p.head();
    p.commit("main", &[("a.md", Some("main\n"))]);
    let main = p.head();
    let repo = p.repo();
    repo.reset(&repo.find_object(base, None).unwrap(), git2::ResetType::Hard, None).unwrap();
    let side = p.commit("side", &[("a.md", Some("side\n"))]);
    repo.reset(&repo.find_object(main, None).unwrap(), git2::ResetType::Hard, None).unwrap();
    p.commit_with("merge", &[], &[side.parse().unwrap()]);

    let list = list_versions_in(&p.root, "a.md").unwrap().versions;

    let shown: Vec<_> = list.iter().map(|v| (v.commit_message.as_str(), v.is_current)).collect();
    assert_eq!(shown, [("side", false), ("main", true), ("add", false)]);
    restore_in(&p.root, "a.md", &side).unwrap();
    assert_eq!(p.read("a.md"), "side\n");
}

// HIS-FR-NQTE: a symbolic link is no version of the file.
#[test]
#[cfg(unix)]
fn a_link_is_no_version() {
    let p = Project::new();
    std::os::unix::fs::symlink("other.md", p.dir.path().join("a.md")).unwrap();
    p.stage("a.md");
    p.commit("link", &[("other.md", Some("o\n"))]);
    std::fs::remove_file(p.dir.path().join("a.md")).unwrap();
    p.commit("file", &[("a.md", Some("a\n"))]);
    assert_eq!(p.rows("a.md"), [row("file", "a.md", VersionStatus::Added)]);
}

// HIS-FR-OAZH, HIS-FR-02, HIS-FR-08: what a file with no history answers.
#[test]
fn a_file_with_no_history_gives_an_empty_list_or_its_refusal() {
    let p = Project::new();
    p.write("new.md", "new\n");
    assert_eq!(list_versions_in(&p.root, "new.md").unwrap().versions, vec![], "unborn branch");
    p.commit("add", &[("a.md", Some("a\n"))]);
    // As the `synthesis` branch has it: a branch with no common commit.
    let repo = p.repo();
    let blob = repo.blob(b"draft\n").unwrap();
    let mut tree = repo.treebuilder(None).unwrap();
    tree.insert("draft.md", blob, 0o100_644).unwrap();
    let tree = repo.find_tree(tree.write().unwrap()).unwrap();
    let who = repo.signature().unwrap();
    repo.commit(Some("refs/heads/synthesis"), &who, &who, "draft", &tree, &[]).unwrap();
    for path in ["new.md", "gone.md", "draft.md"] {
        let list = list_versions_in(&p.root, path).unwrap();
        assert_eq!((list.versions, list.truncated), (vec![], false), "{path}");
    }
    let outside = list_versions_in(&p.root, "../a.md").unwrap_err();
    assert_eq!(outside, crate::library::ERR_PATH_ESCAPES_ROOT);

    let plain = TempDir::new().unwrap();
    let refused = list_versions_in(&RootFs::for_root(plain.path()), "a.md").unwrap_err();
    assert_eq!(refused, crate::changes::ERR_NOT_A_REPO);
}

// HIS-FR-BXJM: either limit cuts the list and says so.
#[test]
fn a_limit_cuts_the_list_and_says_so() {
    let p = Project::new();
    for n in 0..4 {
        p.commit(&format!("c{n}"), &[("a.md", Some(&format!("{n}\n")))]);
    }
    let entity = Entity::open(&p.root, "a.md").unwrap();
    for (limits, versions, truncated, unread) in
        [((4, 4), 4, false, false), ((3, 100), 3, true, false), ((100, 2), 2, false, true)]
    {
        let walk = walk_from(&entity, p.head(), limits).unwrap();
        let cut = (walk.versions.len(), walk.truncated, walk.unread);
        assert_eq!(cut, (versions, truncated, unread), "{limits:?}");
    }
}

// HIS-FR-03, HIS-FR-04, HIS-FR-EPWC: the two sides of each comparison.
#[test]
fn a_comparison_has_the_older_side_first() {
    let p = Project::new();
    let first = p.commit("1", &[("a.md", Some("1\n"))]);
    let second = p.commit("2", &[("a.md", Some("2\n"))]);
    let third = p.commit("3", &[("a.md", Some("3\n"))]);
    p.write("a.md", "now\n");
    let sides = |hash: &str, to: Option<&str>| {
        let detail =
            load_detail(&p.root, "a.md", hash, &CompareTo::from_text(to)).expect("a version");
        assert_eq!(detail.kind, DetailKind::Text);
        let other = detail.other.map(|other| other.hash);
        (detail.revisions.old, detail.revisions.new, other, detail.other_is_newer)
    };
    let text = |text: &str| Some(text.to_string());
    assert_eq!(sides(&second, None), (text("1\n"), text("2\n"), Some(first.clone()), false));
    assert_eq!(sides(&first, Some("previous")), (None, text("1\n"), None, false));
    assert_eq!(sides(&second, Some("current")), (text("2\n"), text("now\n"), None, true));
    assert_eq!(sides(&first, Some(&third)), (text("1\n"), text("3\n"), Some(third.clone()), true));
    assert_eq!(sides(&third, Some(&first)), (text("1\n"), text("3\n"), Some(first.clone()), false));

    let other = p.commit("other file", &[("b.md", Some("b\n"))]);
    for hash in [other.as_str(), "nonsense"] {
        let refused = load_detail(&p.root, "a.md", hash, &CompareTo::Previous).unwrap_err();
        assert_eq!(refused, ERR_UNKNOWN_VERSION);
    }
    let binary = p.commit("binary", &[("a.md", Some("\0"))]);
    let detail = load_detail(&p.root, "a.md", &binary, &CompareTo::Previous).unwrap();
    assert_eq!((detail.revisions.is_binary, detail.revisions.new), (true, None));
}

// HIS-FR-03, HIS-FR-05: a Flow has its body and its references at the version.
#[test]
fn a_flow_names_which_references_the_version_holds() {
    let p = Project::new();
    let body = r#"{"references":["a.md"],"items":[{"artifactIds":["late.md","a.md"]}]}"#;
    let old = p.commit("plan", &[("plan.flow", Some(body)), ("a.md", Some("a\n"))]);
    p.commit("later", &[("late.md", Some("late\n"))]);

    let detail = load_detail(&p.root, "plan.flow", &old, &CompareTo::Previous).unwrap();

    assert_eq!(detail.kind, DetailKind::Flow);
    assert_eq!(detail.body.as_deref(), Some(body));
    let named = |id: &str, present| FlowReference { id: id.to_string(), present };
    assert_eq!(detail.references, Some(vec![named("a.md", true), named("late.md", false)]));
}

// HIS-FR-06, HIS-FR-CZIK: one new commit that holds the one path. The staged
// and the changed files of the author stay as they are.
#[test]
fn a_restore_commits_the_one_file_and_leaves_other_work_alone() {
    let p = Project::new();
    let first = p.commit("1", &[("a.md", Some("1\n")), ("b.md", Some("b\n"))]);
    p.commit("2", &[("a.md", Some("2\n"))]);
    let before = p.head();
    p.write("b.md", "changed\n");
    p.write("staged.md", "staged\n");
    p.stage("staged.md");

    let made = restore_in(&p.root, "a.md", &first).unwrap();

    let repo = p.repo();
    let commit = repo.head().unwrap().peel_to_commit().unwrap();
    assert_eq!(commit.id().to_string(), made.commit_id);
    assert_eq!(commit.parent_id(0).unwrap(), before);
    assert_eq!(commit.message().unwrap(), format!("Restore a.md to version {}", &first[..7]));
    let files = crate::git::commit_files_for(p.dir.path(), &made.commit_id).unwrap();
    assert_eq!(files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), vec!["a.md"]);
    assert_eq!(p.read("a.md"), "1\n");
    let status = |path: &str| repo.status_file(std::path::Path::new(path)).unwrap();
    assert_eq!(status("a.md"), git2::Status::CURRENT);
    assert_eq!(status("b.md"), git2::Status::WT_MODIFIED);
    assert_eq!(status("staged.md"), git2::Status::INDEX_NEW);
}

// HIS-FR-MRTD: each refusal writes nothing and makes no commit.
#[test]
fn a_refused_restore_changes_nothing() {
    let p = Project::new();
    let first = p.commit("1", &[("a.md", Some("1\n")), ("plan.flow", Some("no plan"))]);
    let gone = p.commit("gone", &[("a.md", None), ("plan.flow", None)]);
    let last = p.commit("2", &[("a.md", Some("2\n"))]);
    let head = p.head();
    let refused = |path: &str, hash: &str, code: &str| {
        let reason = restore_in(&p.root, path, hash).unwrap_err();
        assert!(reason == code, "{path} {hash}: {reason}");
        assert_eq!(p.head(), head, "{code}");
    };
    refused("a.md", "nonsense", ERR_UNKNOWN_VERSION);
    refused("a.md", &gone, ERR_VERSION_HAS_NO_FILE);
    refused("a.md", &last, ERR_NOTHING_TO_RESTORE);
    // PST-FR-28: the reason of an invalid Flow is the report of its check.
    let report = crate::artifacts::check_flow_body(&p.root, "plan.flow", "no plan").unwrap_err();
    refused("plan.flow", &first, &report);
    assert!(!p.dir.path().join("plan.flow").exists());
    // Git does not hold this file, so nothing could bring it back.
    p.write("plan.flow", "mine");
    refused("plan.flow", &first, ERR_UNCOMMITTED_CHANGES);
    assert_eq!(p.read("plan.flow"), "mine");

    p.write("a.md", "edited\n");
    refused("a.md", &first, ERR_UNCOMMITTED_CHANGES);
    p.stage("a.md");
    refused("a.md", &first, ERR_UNCOMMITTED_CHANGES);
    assert_eq!(p.read("a.md"), "edited\n");

    let repo = p.repo();
    repo.reset(&repo.find_object(head, None).unwrap(), git2::ResetType::Hard, None).unwrap();
    repo.set_head_detached(head).unwrap();
    refused("a.md", &first, ERR_DETACHED_HEAD);
}

// HIS-FR-06, HIS-FR-KFYR: a version from before a rename comes back at the path
// that the file has now.
#[test]
fn a_restore_of_a_version_with_another_path_writes_the_present_path() {
    let p = Project::new();
    let first = p.commit("add", &[("a.md", Some(LONG))]);
    p.commit("move", &[("a.md", None), ("docs/a.md", Some(LONG))]);
    p.commit("edit", &[("docs/a.md", Some("other\n"))]);

    let made = restore_in(&p.root, "docs/a.md", &first).unwrap();

    assert_eq!(p.read("docs/a.md"), LONG);
    assert!(!p.dir.path().join("a.md").exists());
    let files = crate::git::commit_files_for(p.dir.path(), &made.commit_id).unwrap();
    assert_eq!(files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), vec!["docs/a.md"]);
}

// HIS-FR-08, HIS-FR-MRTD: a file of a submodule has the versions of its own
// repository, and no restore.
#[test]
fn a_file_of_a_submodule_is_listed_and_not_restored() {
    use crate::changes::repo_set::tests::fixture::{commit_all, write, Superproject};
    let project = Superproject::new(&[("main.md", "m\n")]);
    let sub = project.add_submodule("", "libs/one", &[("a.md", "1\n")]);
    write(&sub, "a.md", "2\n");
    commit_all(&sub, "in the submodule");
    let root = RootFs::for_root(project.root());

    let list = list_versions_in(&root, "libs/one/a.md").unwrap().versions;

    let shown: Vec<_> = list.iter().map(|v| v.commit_message.as_str()).collect();
    assert_eq!(shown, ["in the submodule", "origin init"]);
    let reason = restore_in(&root, "libs/one/a.md", &list[1].hash).unwrap_err();
    assert_eq!(reason, ERR_IN_SUBMODULE);
}

// HIS-FR-YHPA, GTC-FR-PNWE: a commit that fails leaves the file and the index as
// they were, so the restore works when the cause is gone. One lock stops the
// commit before the index is written, and the other one after it.
#[test]
fn a_failed_commit_puts_the_file_back() {
    let p = Project::new();
    let first = p.commit("1", &[("a.md", Some("1\n")), ("gone.md", Some("g\n"))]);
    p.commit("2", &[("a.md", Some("2\n")), ("gone.md", None)]);
    let branch = p.repo().head().unwrap().name().unwrap().to_string();
    for lock in ["index".to_string(), branch] {
        let lock = p.dir.path().join(format!(".git/{lock}.lock"));
        std::fs::write(&lock, "").unwrap();
        for path in ["a.md", "gone.md"] {
            restore_in(&p.root, path, &first).unwrap_err();
        }
        std::fs::remove_file(&lock).unwrap();

        assert_eq!(p.read("a.md"), "2\n");
        assert!(!p.dir.path().join("gone.md").exists());
        assert!(p.repo().statuses(None).unwrap().is_empty(), "{}", lock.display());
    }
    restore_in(&p.root, "a.md", &first).unwrap();
    restore_in(&p.root, "gone.md", &first).unwrap();
}
