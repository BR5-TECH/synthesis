use super::*;

const TASK: &str = ".synthesis/drafts/Core/18f0a1b2c3d-0001-00c0ffee";

struct Bench {
    _dir: tempfile::TempDir,
    repo: Repository,
}

impl Bench {
    fn new() -> Bench {
        let dir = tempfile::tempdir().unwrap();
        let repo = Repository::init(dir.path()).unwrap();
        Bench { _dir: dir, repo }
    }

    fn tree(&self, files: &[(&str, &str)]) -> Tree<'_> {
        let mut index = git2::Index::new().unwrap();
        for (path, text) in files {
            index.add(&entry(path, (self.repo.blob(text.as_bytes()).unwrap(), 0o100_644))).unwrap();
        }
        self.repo.find_tree(index.write_tree_to(&self.repo).unwrap()).unwrap()
    }

    /// Join three lists of files.
    fn join(
        &self,
        before: &[(&str, &str)],
        here: &[(&str, &str)],
        there: &[(&str, &str)],
    ) -> (Vec<(String, String)>, Vec<Found>) {
        let (b, h, t) = (self.tree(before), self.tree(here), self.tree(there));
        let joined = join_trees(&self.repo, Some(&b), &h, &t, &|_| Ok(None)).unwrap();
        let side = self.repo.find_tree(joined.tree).unwrap();
        let mut files = Vec::new();
        side.walk(git2::TreeWalkMode::PreOrder, |folder, entry| {
            if entry.kind() == Some(git2::ObjectType::Blob) {
                let text = text_of(&self.repo, entry.id()).unwrap();
                files.push((format!("{}{}", folder, entry.name().unwrap()), text));
            }
            git2::TreeWalkResult::Ok
        })
        .unwrap();
        (files, joined.found)
    }
}

fn record(name: &str, status: &str, at: &str) -> String {
    format!("id = \"18f0a1b2c3d-0001-00c0ffee\"\nname = \"{name}\"\npromptPath = \"{name}.md\"\nstatus = \"{status}\"\nupdatedAt = \"{at}\"\n")
}

/// The files of the one task of these tests.
fn task(
    dir: &str,
    record: &str,
    text: (&str, &str),
    more: &[(&str, &str)],
) -> Vec<(String, String)> {
    let mut files = vec![
        (format!("{dir}/draft.toml"), record.to_string()),
        (format!("{dir}/files/{}.md", text.0), text.1.to_string()),
    ];
    files.extend(more.iter().map(|(rel, text)| (format!("{dir}/{rel}"), text.to_string())));
    files
}

fn refs(files: &[(String, String)]) -> Vec<(&str, &str)> {
    files.iter().map(|(path, text)| (path.as_str(), text.as_str())).collect()
}

fn kinds(found: &[Found]) -> Vec<(UnitKind, PieceKind, String)> {
    found.iter().map(|f| (f.unit.kind, f.clash.piece.kind, f.clash.piece.key.join("/"))).collect()
}

const TEXT: &str = "# T\n\nA\n\nB\n\nC\n";

// CFR-FR-DIPG, CFR-FR-GKRP, CFR-FR-EGUV: what two people do to one task fits together.
#[test]
fn changes_of_one_task_join() {
    let bench = Bench::new();
    let base = task(TASK, &record("Refunds", "active", "1"), ("Refunds", TEXT), &[]);
    let moved = TASK.replace("Core", "Pay/In");
    let proof = |at: &str, page: &str| {
        task(
            TASK,
            &record("Refunds", "active", "1"),
            ("Refunds", TEXT),
            &[("proof.html", page), ("proof.toml", &format!("saved_at = \"{at}\"\n"))],
        )
    };
    let edited = "# T\n\nA\n\nB\n\nC2\n";
    for (case, here, there, joined) in [
        (
            "two passages and two save times",
            task(
                TASK,
                &record("Refunds", "active", "3"),
                ("Refunds", "# T\n\nA2\n\nB\n\nC\n"),
                &[],
            ),
            task(TASK, &record("Refunds", "active", "2"), ("Refunds", edited), &[]),
            task(
                TASK,
                &record("Refunds", "active", "3"),
                ("Refunds", "# T\n\nA2\n\nB\n\nC2\n"),
                &[],
            ),
        ),
        (
            "a new name here, new text there",
            task(TASK, &record("Refunds in parts", "active", "2"), ("Refunds in parts", TEXT), &[]),
            task(TASK, &record("Refunds", "active", "2"), ("Refunds", edited), &[]),
            task(
                TASK,
                &record("Refunds in parts", "active", "2"),
                ("Refunds in parts", edited),
                &[],
            ),
        ),
        (
            "another folder here, a new name and an image there",
            task(&moved, &record("Refunds", "active", "1"), ("Refunds", TEXT), &[]),
            task(
                TASK,
                &record("Parts", "active", "2"),
                ("Parts", TEXT),
                &[("files/images/a.png", "x")],
            ),
            task(
                &moved,
                &record("Parts", "active", "2"),
                ("Parts", TEXT),
                &[("files/images/a.png", "x")],
            ),
        ),
        ("two proofs", proof("2", "new"), proof("1", "old"), proof("2", "new")),
        (
            "implemented here, no edits there",
            task(TASK, &record("Refunds", "graduated", "2"), ("Refunds", TEXT), &[]),
            task(
                TASK,
                &record("Refunds", "active", "3"),
                ("Refunds", TEXT),
                &[("files/images/b.png", "y")],
            ),
            task(
                TASK,
                &record("Refunds", "graduated", "3"),
                ("Refunds", TEXT),
                &[("files/images/b.png", "y")],
            ),
        ),
    ] {
        let (mut files, found) = bench.join(&refs(&base), &refs(&here), &refs(&there));
        assert_eq!(kinds(&found), [], "{case}");
        let mut joined = joined;
        files.sort();
        joined.sort();
        assert_eq!(files, joined, "{case}");
    }
}

// CFR-FR-FLBQ, CFR-FR-HESI, CFR-FR-GLLW, CFR-FR-TCMF: the pieces of a task with two
// versions, and the version that stays in use.
#[test]
fn a_piece_of_a_task_with_two_versions_is_a_conflict() {
    let bench = Bench::new();
    let of = |dir: &str, name: &str, status: &str, text: &str, image: &str| {
        task(dir, &record(name, status, "1"), (name, text), &[("files/images/a.png", image)])
    };
    let base = of(TASK, "Refunds", "active", TEXT, "x");
    let folder = |name: &str| TASK.replace("Core", name);
    use PieceKind::{Edits, Image, Place, Presence, Text, Value as OneValue};
    let edited = "# T\n\nA\n\nB2\n\nC\n";
    for (case, here, there, key, kind, kept_here) in [
        (
            "the passage",
            of(TASK, "Refunds", "active", "# T\n\nA\n\nB1\n\nC\n", "x"),
            of(TASK, "Refunds", "active", edited, "x"),
            "text",
            Text,
            false,
        ),
        (
            "the name",
            of(TASK, "One", "active", TEXT, "x"),
            of(TASK, "Two", "active", TEXT, "x"),
            "name",
            OneValue,
            false,
        ),
        (
            "the folder",
            of(&folder("One"), "Refunds", "active", TEXT, "x"),
            of(&folder("Two"), "Refunds", "active", TEXT, "x"),
            "folder",
            Place,
            false,
        ),
        (
            "the image",
            of(TASK, "Refunds", "active", TEXT, "y"),
            of(TASK, "Refunds", "active", TEXT, "z"),
            "files/images/a.png",
            Image,
            false,
        ),
        ("deleted there", of(TASK, "Refunds", "active", edited, "x"), vec![], "", Presence, false),
        ("deleted here", vec![], of(TASK, "Refunds", "active", edited, "x"), "", Presence, false),
        (
            "implemented there",
            of(TASK, "Refunds", "active", edited, "x"),
            of(TASK, "Refunds", "graduated", TEXT, "x"),
            "text",
            Edits,
            false,
        ),
        (
            "implemented here",
            of(TASK, "Refunds", "graduated", TEXT, "x"),
            of(TASK, "Refunds", "active", edited, "x"),
            "text",
            Edits,
            true,
        ),
    ] {
        let (mut files, found) = bench.join(&refs(&base), &refs(&here), &refs(&there));
        assert_eq!(kinds(&found), [(UnitKind::Task, kind, key.to_string())], "{case}");
        assert_eq!(found[0].kept_here, kept_here, "{case}");
        assert_eq!(found[0].unit.id.as_deref(), Some("18f0a1b2c3d-0001-00c0ffee"), "{case}");
        let mut expected = if case == "implemented here" { here } else { there };
        files.sort();
        expected.sort();
        assert_eq!(files, expected, "{case}");
        // CFR-FR-GUGD.
        assert!(files.iter().all(|(_, text)| !text.contains("<<<<<<<")), "{case}");
    }
}

// CFR-FR-KNCM, CFR-FR-IFHX, CFR-FR-LTQC: the other files of the branch.
#[test]
fn each_other_file_joins_by_its_rule() {
    let bench = Bench::new();
    let note =
        |body: &str, at: &str| format!("id = \"n1\"\nbody = \"{body}\"\nupdatedAt = \"{at}\"\n");
    let (n0, n1, n2) = (note("Ask", "1"), note("Ask the bank", "2"), note("Ask Ben", "3"));
    let settings = ("a/.synthesis/project.toml", ".synthesis/project.toml");
    use PieceKind::{File, Presence, Value as OneValue};
    for (case, path, before, here, there, expected) in [
        ("two settings", settings.1, "a = 1\nb = 1\n", "a = 2\nb = 1\n", "a = 1\nb = 2\n", vec![]),
        (
            "one setting, in a folder of the repository",
            settings.0,
            "a = 1\n",
            "a = 2\n",
            "a = 3\n",
            vec![(UnitKind::Setting, OneValue, "a")],
        ),
        (
            "a file type",
            ".synthesis/library.toml",
            "",
            "[assignments.\"d.md\"]\ntype = \"doc\"\n",
            "[assignments.\"d.md\"]\ntype = \"spec\"\n",
            vec![(UnitKind::FileType, OneValue, "assignments/d.md/type")],
        ),
        (
            "a note",
            ".synthesis/notes/n1.toml",
            &n0,
            &n1,
            &n2,
            vec![(UnitKind::Note, PieceKind::Text, "body")],
        ),
        (
            "a file that nobody knows",
            ".synthesis/labels.toml",
            "a = 1\nb = 1\n",
            "a = 2\nb = 1\n",
            "a = 1\nb = 2\n",
            vec![(UnitKind::Other, File, "")],
        ),
        (
            "a record that cannot be read",
            ".synthesis/agents/a1.toml",
            "nickname = \"H\"\n",
            "nickname = ",
            "nickname = \"K\"\n",
            vec![(UnitKind::Agent, File, "")],
        ),
        ("a file of the application", ".synthesis/drafts/.gitignore", "a", "b", "c", vec![]),
    ] {
        let (files, found) = bench.join(&[(path, before)], &[(path, here)], &[(path, there)]);
        let expected: Vec<_> =
            expected.into_iter().map(|(u, p, k): (_, _, &str)| (u, p, k.to_string())).collect();
        assert_eq!(kinds(&found), expected, "{case}");
        let text = &files[0].1;
        assert_eq!(text == there, case != "two settings", "{case}: {text}");
    }
    // CFR-FR-HESI.
    let (files, found) =
        bench.join(&[(".synthesis/notes/n1.toml", &n0)], &[(".synthesis/notes/n1.toml", &n1)], &[]);
    assert_eq!((files.len(), kinds(&found)), (0, vec![(UnitKind::Note, Presence, String::new())]));
    assert_eq!(found[0].unit.name, "Ask the bank");
}

// CFR-FR-APGI: a new kind of file on the branch needs a rule here and a view in the
// panel. This test fails until it has the rule.
#[test]
fn each_path_of_the_branch_has_a_rule() {
    for name in crate::synthesis_store::MOVED {
        let below =
            [String::new(), "/x.toml".into(), "/18f0a1b2c3d-0001-00c0ffee/draft.toml".into()];
        let has_rule = below.iter().any(|rest| {
            let (kind, join) = rule_of(&format!(".synthesis/{name}{rest}"));
            kind != UnitKind::Other && join != Join::Whole
        });
        assert!(has_rule, "{name} has no entry in JOINS");
    }
    assert_eq!(rule_of(".synthesis/drafts/my file.md"), (UnitKind::Other, Join::Whole));
    assert_eq!(rule_of("README.md"), (UnitKind::Other, Join::Whole));
}

/// What stands below `.synthesis/` and never goes on the branch.
const LOCAL: &[&str] = &[
    "local.toml",
    ".gitignore",
    "statistics",
    "comments",
    "tmp",
    "images",
    "streams",
    "w",
    "workstreams",
    "store.toml",
    "skills",
    "roles",
    "proposals",
    "proofs",
    "playbooks",
    "locks",
    "cache",
];

// CFR-FR-APGI: each path below `.synthesis/` that the code names has a rule, or it is known
// as local. A new file of the project fails here until somebody decides which one it is.
#[test]
fn each_path_that_the_code_names_has_a_rule_or_is_local() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut folders = vec![source];
    let named = regex::Regex::new(
        r#"(?:\.synthesis"\)|synthesis_dir\([a-z]+\))\s*\.join\((?:"([^"/]+)|([A-Z_]+)\))|\.synthesis/([A-Za-z.][A-Za-z0-9_.-]*)"#,
    )
    .unwrap();
    let tests =
        regex::Regex::new(r"#\[cfg\(test\)\]\s*(?:pub(?:\([a-z]+\))? )?mod \w+ \{").unwrap();
    let mut unknown = std::collections::BTreeSet::new();
    let mut seen = std::collections::BTreeSet::new();
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap().map(Result::unwrap) {
            let (path, name) = (entry.path(), entry.file_name().to_string_lossy().to_string());
            if path.is_dir() {
                folders.extend((name != "tests").then_some(path));
                continue;
            }
            if !name.ends_with(".rs") || name.contains("test") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let code = tests.split(&text).next().unwrap();
            let lines = code.lines().filter(|line| !line.trim_start().starts_with("//"));
            let code = lines.collect::<Vec<_>>().join("\n");
            for found in named.captures_iter(&code) {
                let mut first = found.iter().skip(1).flatten().next().unwrap().as_str().to_string();
                if first.chars().all(|c| c.is_ascii_uppercase() || c == '_') {
                    // A constant of the same file.
                    let value =
                        regex::Regex::new(&format!("const {first}: &str = \"([^\"/]+)")).unwrap();
                    first = value.captures(&code).map_or(first, |found| found[1].to_string());
                }
                let has_rule =
                    JOINS.iter().any(|(rule, ..)| rule.split('/').next() == Some(&first));
                seen.insert(first.clone());
                if !has_rule && !LOCAL.contains(&first.as_str()) {
                    unknown.insert((first, name.clone()));
                }
            }
        }
    }
    assert!(unknown.is_empty(), "no rule in JOINS, and not in LOCAL: {unknown:?}");
    assert!(
        ["project.toml", "agents", "drafts"].iter().all(|name| seen.contains(*name)),
        "{seen:?}"
    );
}

// CFR-FR-ADDC: two computers took over one old task, and no common commit has it. The
// newest version that both had is the one before.
#[test]
fn a_task_with_no_common_commit_joins_from_the_version_that_both_had() {
    let bench = Bench::new();
    let of = |text: &str| task(TASK, &record("T", "active", "1"), ("T", text), &[]);
    let (old, here, there) = (of(TEXT), of("# T\n\nA1\n\nB\n\nC\n"), of("# T\n\nA\n\nB\n\nC1\n"));
    let old = bench.tree(&refs(&old));
    let (here, there) = (bench.tree(&refs(&here)), bench.tree(&refs(&there)));
    let older = |path: &str| Ok(old.get_path(std::path::Path::new(path)).ok().map(|e| e.id()));
    let joined = join_trees(&bench.repo, None, &here, &there, &older).unwrap();
    assert_eq!(kinds(&joined.found), []);
    let tree = bench.repo.find_tree(joined.tree).unwrap();
    let text = tree.get_path(std::path::Path::new(&format!("{TASK}/files/T.md"))).unwrap();
    assert_eq!(text_of(&bench.repo, text.id()).unwrap(), "# T\n\nA1\n\nB\n\nC1\n");
}

// No path of the branch leads out of its folder, also where a remote takes such a tree.
#[test]
fn a_path_that_leaves_its_folder_ends_the_join() {
    let bench = Bench::new();
    let odb = bench.repo.odb().unwrap();
    let blob = bench.repo.blob(b"x").unwrap();
    let mut raw = b"100644 ..\0".to_vec();
    raw.extend_from_slice(blob.as_bytes());
    let tree = odb.write(git2::ObjectType::Tree, &raw).and_then(|id| bench.repo.find_tree(id));
    // A Git library that refuses the tree is safe too.
    if let Ok(tree) = tree {
        assert!(Side::of(Some(&tree)).is_err());
    }
}
