//! What an agent answers, checked against a real repository: the names and the
//! quotes (DRF-FR-EUAP, DRF-FR-ZHQV, DRF-FR-YBXV), and the proof of a newer
//! decision in its history (DRF-FR-KUOZ).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use git2::{Oid, Repository};
use serde_json::{json, Value};

use super::answers::{check_findings, read_findings, read_scope, AgentDifference, Checked, Known};
use super::history::{changes_quoted_hld, proof_of};
use super::model::{Area, HldEdit, Kind, Level, Side};
use super::sources::Sources;

const HLD: &str = "docs/HLD.md";
const SPEC: &str = "specs/run.md";
const CODE: &str = "src/run.rs";
const OLD_TEXT: &str = "After a ready review, the run merges its branch itself.";
const NEW_TEXT: &str = "A completed run opens a pull request for the author.";

struct Project {
    dir: tempfile::TempDir,
}

impl Project {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        Repository::init(dir.path()).unwrap();
        Self { dir }
    }

    fn repo(&self) -> Repository {
        Repository::open(self.dir.path()).unwrap()
    }

    /// One commit at the instant `time` with exactly `files` changed. `None`
    /// removes a file.
    fn commit(&self, time: i64, files: &[(&str, Option<&str>)]) -> Oid {
        self.commit_on(time, files, None)
    }

    fn commit_on(&self, time: i64, files: &[(&str, Option<&str>)], parents: Option<&[Oid]>) -> Oid {
        let repo = self.repo();
        let head = repo.head().ok().and_then(|h| h.target());
        let parents: Vec<Oid> =
            parents.map(<[Oid]>::to_vec).unwrap_or_else(|| head.into_iter().collect());
        let found: Vec<git2::Commit<'_>> =
            parents.iter().map(|oid| repo.find_commit(*oid).unwrap()).collect();
        let mut index = git2::Index::new().unwrap();
        if let Some(first) = found.first() {
            index.read_tree(&first.tree().unwrap()).unwrap();
        }
        for (path, text) in files {
            match text {
                Some(text) => {
                    let entry = git2::IndexEntry {
                        ctime: git2::IndexTime::new(0, 0),
                        mtime: git2::IndexTime::new(0, 0),
                        dev: 0,
                        ino: 0,
                        mode: 0o100644,
                        uid: 0,
                        gid: 0,
                        file_size: 0,
                        id: repo.blob(text.as_bytes()).unwrap(),
                        flags: 0,
                        flags_extended: 0,
                        path: path.as_bytes().to_vec(),
                    };
                    index.add(&entry).unwrap();
                }
                None => index.remove(Path::new(path), 0).unwrap(),
            }
        }
        let tree = repo.find_tree(index.write_tree_to(&repo).unwrap()).unwrap();
        let at = git2::Time::new(1_700_000_000 + time, 0);
        let by = git2::Signature::new("A", "a@example.com", &at).unwrap();
        let parents: Vec<&git2::Commit<'_>> = found.iter().collect();
        let made = repo.commit(None, &by, &by, "a change", &tree, &parents).unwrap();
        repo.set_head_detached(made).unwrap();
        made
    }

    /// The sources at HEAD, with `hld` as the text of the active worktree.
    fn sources(&self, hld: &str) -> Sources {
        let repo = self.repo();
        let commit = repo.head().unwrap().target().unwrap();
        let hld = BTreeMap::from([(HLD.to_string(), hld.to_string())]);
        Sources::new(repo, commit, Path::new(""), hld)
    }
}

fn side(level: Level, path: &str, quote: &str) -> Side {
    Side { level, path: Some(path.into()), line: None, reference: None, quote: Some(quote.into()) }
}

fn text(line: &str) -> String {
    format!("# A title\n\n{line}\n")
}

type Files = Vec<(&'static str, Option<String>)>;

/// The files of one commit of a case.
fn files(list: &[(&'static str, Option<&str>)]) -> Files {
    list.iter().map(|(path, line)| (*path, line.map(text))).collect()
}

// DRF-FR-KUOZ: a decision is a commit that changed the quoted text of the
// specification or of the code, and that is newer than the last change of the
// quoted text of the HLD. `proof` is the position of that commit.
#[test]
fn only_a_newer_change_of_a_quoted_text_proves_a_decision() {
    let code = "open_pull_request(run)?; // for the author";
    let spec_only = |quote: &str| vec![side(Level::Specification, SPEC, quote)];
    let reflowed = NEW_TEXT.replace(" pull", "\n  pull");
    struct Case {
        name: &'static str,
        commits: Vec<Files>,
        /// The HLD of the active worktree, where it is not the committed one.
        hld: Option<&'static str>,
        others: Vec<Side>,
        named: Option<usize>,
        proof: Option<usize>,
    }
    let case = |name, commits, others, proof| Case {
        name,
        commits,
        hld: None,
        others,
        named: None,
        proof,
    };
    let first = || files(&[(HLD, Some(OLD_TEXT)), (SPEC, Some("Old."))]);
    let decided = || files(&[(SPEC, Some(NEW_TEXT))]);
    let cases = vec![
        case("the specification is newer", vec![first(), decided()], spec_only(NEW_TEXT), Some(1)),
        case(
            "the HLD text is newer",
            vec![files(&[(SPEC, Some(NEW_TEXT))]), files(&[(HLD, Some(OLD_TEXT))])],
            spec_only(NEW_TEXT),
            None,
        ),
        case(
            "one commit wrote both",
            vec![files(&[(HLD, Some(OLD_TEXT)), (SPEC, Some(NEW_TEXT))])],
            spec_only(NEW_TEXT),
            None,
        ),
        case(
            "another change of the file is no decision",
            vec![
                files(&[(HLD, Some("Older.")), (SPEC, Some(NEW_TEXT))]),
                files(&[(HLD, Some(OLD_TEXT))]),
                vec![(SPEC, Some(format!("{}\nMore.\n", text(NEW_TEXT))))],
            ],
            spec_only(NEW_TEXT),
            None,
        ),
        case(
            "other white space is no decision",
            vec![
                files(&[(SPEC, Some(NEW_TEXT))]),
                files(&[(HLD, Some(OLD_TEXT))]),
                vec![(SPEC, Some(text(&reflowed)))],
            ],
            spec_only(NEW_TEXT),
            None,
        ),
        case(
            "a move to another file is no decision",
            vec![
                files(&[("specs/old.md", Some(NEW_TEXT))]),
                files(&[(HLD, Some(OLD_TEXT))]),
                files(&[("specs/old.md", None), (SPEC, Some(NEW_TEXT))]),
            ],
            spec_only(NEW_TEXT),
            None,
        ),
        case(
            "a decision before a move still counts",
            vec![
                files(&[(HLD, Some(OLD_TEXT)), ("specs/old.md", Some("Old."))]),
                files(&[("specs/old.md", Some(NEW_TEXT))]),
                files(&[("specs/old.md", None), (SPEC, Some(NEW_TEXT))]),
            ],
            spec_only(NEW_TEXT),
            Some(1),
        ),
        Case {
            hld: Some("After a ready review, the run asks the author."),
            ..case(
                "the HLD text is not committed",
                vec![first(), decided()],
                spec_only(NEW_TEXT),
                None,
            )
        },
        case(
            "the specification comes before the code",
            vec![first(), files(&[(CODE, Some(code))]), decided()],
            vec![side(Level::Code, CODE, code), side(Level::Specification, SPEC, NEW_TEXT)],
            Some(2),
        ),
        Case {
            named: Some(1),
            ..case(
                "the commit that the agent names, where it is a proof",
                vec![first(), files(&[(CODE, Some(code))]), decided()],
                vec![side(Level::Code, CODE, code), side(Level::Specification, SPEC, NEW_TEXT)],
                Some(1),
            )
        },
        Case {
            named: Some(0),
            ..case(
                "a named commit that proves nothing",
                vec![first(), decided()],
                spec_only(NEW_TEXT),
                Some(1),
            )
        },
        case(
            "a second HLD text is newer",
            vec![
                first(),
                decided(),
                files(&[("docs/HLD2.md", Some("A run asks the author first."))]),
            ],
            vec![
                side(Level::Specification, SPEC, NEW_TEXT),
                side(Level::Hld, "docs/HLD2.md", "A run asks the author first."),
            ],
            None,
        ),
        case(
            "no level but the HLD speaks",
            vec![first(), decided()],
            vec![Side { path: None, quote: None, ..side(Level::Code, "", "") }],
            None,
        ),
    ];
    for case in cases {
        let project = Project::new();
        let mut made = Vec::new();
        let mut committed = String::new();
        for (at, commit) in case.commits.iter().enumerate() {
            let changed: Vec<(&str, Option<&str>)> =
                commit.iter().map(|(path, text)| (*path, text.as_deref())).collect();
            if let Some((_, Some(hld))) = changed.iter().find(|(path, _)| *path == HLD) {
                committed = hld.to_string();
            }
            made.push(project.commit(at as i64, &changed));
        }
        let sources = project.sources(&case.hld.map(text).unwrap_or(committed));
        let mut sides = vec![side(Level::Hld, HLD, case.hld.unwrap_or(OLD_TEXT))];
        sides.extend(case.others);
        let named = case.named.map(|at| made[at].to_string()[..10].to_string());
        let proof = proof_of(&sources, &sides, named.as_deref());
        assert_eq!(proof, case.proof.map(|at| made[at]), "{}", case.name);
    }
}

// DRF-FR-KUOZ: a decision on a branch that was merged after a change of the HLD
// is newer only where its commit is.
#[test]
fn a_decision_of_a_merged_branch_is_compared_by_its_time() {
    for (branch_time, proves) in [(5, true), (1, false)] {
        let project = Project::new();
        let base = project.commit(0, &[(HLD, Some("Older.\n")), (SPEC, Some("Old.\n"))]);
        let decision = project.commit(branch_time, &[(SPEC, Some(NEW_TEXT))]);
        let hld = project.commit_on(3, &[(HLD, Some(OLD_TEXT))], Some(&[base]));
        project.commit_on(9, &[(SPEC, Some(NEW_TEXT))], Some(&[hld, decision]));
        let sides = [side(Level::Hld, HLD, OLD_TEXT), side(Level::Specification, SPEC, NEW_TEXT)];
        let proof = proof_of(&project.sources(OLD_TEXT), &sides, None);
        assert_eq!(proof, proves.then_some(decision), "{branch_time}");
    }
}

fn features() -> BTreeSet<String> {
    BTreeSet::from(["RUN-1".to_string()])
}

fn specifications() -> BTreeSet<String> {
    BTreeSet::from([SPEC.to_string()])
}

/// A project with one HLD file, one specification, and one code file.
fn small_project() -> (Project, Sources) {
    let project = Project::new();
    let hld = format!("### Runs\n\n- **RUN-1 End.** {OLD_TEXT}\n\n```mermaid\nflowchart TD\n  run --> merge\n```\n\n```mermaid\nflowchart TD\n  broken --> [before\n```\n");
    project.commit(0, &[(HLD, Some(&hld)), (SPEC, Some(NEW_TEXT)), (CODE, Some("fn end() {}\n"))]);
    let sources = project.sources(&hld);
    (project, sources)
}

// DRF-FR-XQZZ, DRF-FR-EUAP: the parts name features, files, and folders of the
// project alone. Each problem is named, and a path that leaves the project does
// not exist.
#[test]
fn a_scope_answer_names_what_the_project_has() {
    let (_project, sources) = small_project();
    let (features, specifications) = (&features(), &specifications());
    let known =
        Known { area: Area::Built, sources: &sources, features, specifications, plan: None };
    let part = |title: &str, features: &[&str], specs: &[&str], code: &[&str]| json!({ "title": title, "feature_ids": features, "specifications": specs, "code_paths": code });
    let good =
        json!({ "parts": [part(" Runs ", &["RUN-1"], &["./specs/run.md"], &["src/", CODE])] });
    let parts = read_scope(&good, &known).expect("a good answer");
    assert_eq!(parts[0].title, "Runs");
    assert_eq!(parts[0].specifications, [SPEC]);
    assert_eq!(parts[0].code_paths, ["src", CODE]);

    for (name, answer, problems) in [
        ("no part", json!({ "parts": [] }), &["1 to 200"][..]),
        (
            "201 parts",
            json!({ "parts": vec![part("A", &["RUN-1"], &[], &[]); 201] }),
            &["1 to 200"],
        ),
        ("another shape", json!({ "part": "x" }), &["shape"]),
        ("a blank title", json!({ "parts": [part(" ", &["RUN-1"], &[], &[])] }), &["blank title"]),
        ("nothing named", json!({ "parts": [part("A", &[], &[], &[])] }), &["names no feature"]),
        ("9 specifications", json!({ "parts": [part("A", &[], &[SPEC; 9], &[])] }), &["divide it"]),
        (
            "two unknown names",
            json!({ "parts": [part("A", &["RUN-7"], &["specs/no.md"], &[])] }),
            &["`RUN-7`", "`specs/no.md`"],
        ),
        (
            "a folder as a specification",
            json!({ "parts": [part("A", &[], &["specs"], &[])] }),
            &["`specs`"],
        ),
        (
            "paths outside the project",
            json!({ "parts": [part("A", &[], &[], &["../x", "/etc/hosts", "src/../../x", ".git/config"])] }),
            &["`../x`", "`/etc/hosts`", "`src/../../x`", "`.git/config`"],
        ),
    ] {
        let found = read_scope(&answer, &known).expect_err(name);
        assert_eq!(found.len(), problems.len(), "{name}: {found:?}");
        for (problem, part) in found.iter().zip(problems) {
            assert!(problem.contains(part), "{name}: {problem}");
        }
    }
}

/// A difference that holds against [`small_project`].
fn good() -> Value {
    json!({
        "question": "Does a run merge?", "statement": "It opens a pull request.",
        "feature_ids": ["RUN-1"], "kind": "old_text",
        "sides": [
            { "level": "hld", "path": HLD, "line": -1, "ref": "RUN-1", "quote": OLD_TEXT },
            { "level": "specification", "path": SPEC, "quote": NEW_TEXT },
            { "level": "code" }
        ],
        "answers": {
            "design": { "label": "Yes", "consequence": "It merges.", "edits": [], "work": "Merge it." },
            "built": { "label": "No", "consequence": "You merge.",
                "edits": [{ "path": HLD, "old": OLD_TEXT, "new": NEW_TEXT }] }
        }
    })
}

fn checked(answer: Vec<Value>, tested: Option<&BTreeSet<String>>) -> Checked {
    checked_in(Area::Built, answer, tested)
}

fn checked_in(area: Area, answer: Vec<Value>, tested: Option<&BTreeSet<String>>) -> Checked {
    let (_project, sources) = small_project();
    let answer =
        json!({ "differences": answer, "read_paths": [], "not_checked": [], "more": false });
    let findings = read_findings(&answer).expect("the shape");
    let (features, specifications) = (&features(), &specifications());
    let known = Known { area, sources: &sources, features, specifications, plan: None };
    let earlier = BTreeSet::from(["dc0-1".to_string()]);
    check_findings(findings.differences, &known, &earlier, tested)
}

// DRF-FR-HOOL, DRF-FR-NZVF, DRF-FR-OCRO, DRF-FR-OOVH, DRF-FR-ZHQV, DRF-FR-LZMS, DRF-FR-YBXV, DRF-FR-MHQC, DRF-FR-XTBT,
// DRF-FR-WIDF: a difference holds where
// each name, quote, and edit does. A wrong one is counted, with its problem.
#[test]
fn a_difference_holds_only_with_its_quotes_and_edits() {
    let edit = |old: &str, new: &str| json!({ "path": HLD, "old": old, "new": new });
    let mut drawn = good();
    drawn["answers"]["built"]["edits"] =
        json!([edit("run --> merge", "run --> done"), edit("run --> done", "run --> request")]);
    let held = checked(vec![drawn], None);
    assert_eq!((held.good.len(), held.wrong), (1, 0), "{:?}", held.problems);
    let held = checked(vec![good()], None);
    assert_eq!((held.good.len(), held.wrong), (1, 0), "{:?}", held.problems);
    assert_eq!(held.good[0].sides[0].line, Some(3), "the application finds the line");
    let mut longest = good();
    longest["answers"]["built"]["label"] = json!("é".repeat(80));
    longest["recommended"] = json!({ "answer": "design", "reason": "x".repeat(400) });
    assert_eq!(checked(vec![longest.clone()], None).good.len(), 1);
    longest["recommended"]["reason"] = json!("x".repeat(401));
    assert!(checked(vec![longest], None).problems[0].contains("`reason` has 401"));

    for (name, at, value, problem) in [
        ("a quote that is not there", "/sides/1/quote", json!("It merges."), "does not hold"),
        ("a file that is not there", "/sides/1/path", json!("specs/no.md"), "there is no file"),
        ("a path outside", "/sides/1/path", json!("../../etc/hosts"), "there is no file"),
        ("a path with no quote", "/sides/2", json!({ "level": "code", "path": CODE }), "no quote"),
        ("a quote with no path", "/sides/2", json!({ "level": "code", "quote": "x" }), "no path"),
        ("the wrong level", "/sides/1/level", json!("hld"), "no HLD file"),
        ("an HLD file as code", "/sides/0/level", json!("code"), "is an HLD file"),
        (
            "one side",
            "/sides",
            json!([{ "level": "hld", "path": HLD, "quote": OLD_TEXT }]),
            "2 to 6",
        ),
        ("7 sides", "/sides", json!(vec![json!({ "level": "code" }); 7]), "2 to 6"),
        (
            "no code and no test",
            "/sides/2",
            json!({ "level": "specification" }),
            "`code` or `test`",
        ),
        (
            "an item of the plan",
            "/sides/2",
            json!({ "level": "feature", "ref": "f1", "quote": "x" }),
            "no level `feature`",
        ),
        ("a blank label", "/answers/built/label", json!(" "), "blank label"),
        ("a long label", "/answers/built/label", json!("é".repeat(81)), "81 characters, and 80"),
        ("a long question", "/question", json!("x".repeat(301)), "301 characters, and 300"),
        (
            "a long consequence",
            "/answers/built/consequence",
            json!("x".repeat(601)),
            "`consequence` has 601",
        ),
        ("a long statement", "/statement", json!("x".repeat(601)), "601 characters, and 600"),
        ("a long work", "/answers/design/work", json!("x".repeat(4001)), "4001 characters"),
        ("no quote at all", "/sides", json!([{ "level": "hld" }, { "level": "code" }]), "no side"),
        ("an unknown feature", "/feature_ids", json!(["RUN-9"]), "`RUN-9`"),
        ("a blank statement", "/statement", json!(" "), "blank"),
        ("an answer with no effect", "/answers/design/work", json!(""), "no edit and no work"),
        (
            "an edit that does not match",
            "/answers/built/edits/0/old",
            json!("gone"),
            "byte for byte",
        ),
        (
            "two edits of one text",
            "/answers/built/edits",
            json!([edit(OLD_TEXT, NEW_TEXT), edit(OLD_TEXT, "It ends.")]),
            "edit 2 of the answer `built`: the file does not hold",
        ),
        (
            "an edit that breaks a diagram",
            "/answers/built/edits",
            json!([edit("run --> merge", "run --> [merge"), edit(OLD_TEXT, NEW_TEXT)]),
            "edit 2 of the answer `built`: with the edits up to this one, a diagram does not draw",
        ),
        ("an edit of the code", "/answers/built/edits/0/path", json!(CODE), "no HLD file"),
    ] {
        let mut wrong = good();
        *wrong.pointer_mut(at).unwrap_or_else(|| panic!("{name}: {at}")) = value;
        let found = checked(vec![wrong, good()], None);
        assert_eq!((found.good.len(), found.wrong), (1, 1), "{name}");
        assert!(found.problems[0].contains(problem), "{name}: {}", found.problems[0]);
    }

    // DRF-FR-VQTA: the bounds that a runtime with no schema does not enforce.
    for wrong in [json!({ "differences": vec![good(); 101] }), json!({ "differences": "none" })] {
        assert_eq!(read_findings(&wrong).expect_err("a wrong answer").len(), 1);
    }

    let with = |key: &str, id: &str| {
        let mut out = good();
        out[key] = json!(id);
        out
    };
    // DRF-FR-WIDF: a known difference is not a second one.
    let known = checked(vec![with("same_as", "dc0-1"), with("same_as", "dc0-9")], None);
    assert_eq!((known.good.len(), known.wrong), (0, 1));
    assert_eq!(known.same, BTreeSet::from(["dc0-1".to_string()]), "DRF-FR-BVEA");

    // DRF-FR-YGBV: a confirm turn answers the tested ones alone, each one once.
    let tested = BTreeSet::from(["1".to_string(), "2".to_string()]);
    let confirmed =
        checked(vec![with("id", "2"), with("id", "2"), with("id", "3"), good()], Some(&tested));
    assert_eq!((confirmed.good.len(), confirmed.wrong), (1, 3));
    assert_eq!(confirmed.good[0].id.as_deref(), Some("2"));
}

/// Two behaviors with no test, as an agent gives them.
fn missing_test() -> Value {
    let mut out = good();
    (out["kind"], out["sides"]) = (json!("missing_test"), json!([]));
    out["answers"]["built"] = json!({ "label": "No", "consequence": "It stays.", "work": "None" });
    out["behaviors"] = json!([
        { "text": "It opens one.", "ref": "RUN-1", "path": SPEC, "quote": NEW_TEXT },
        { "text": "It merges.", "path": HLD, "quote": OLD_TEXT },
    ]);
    out
}

// DRF-FR-OBXQ, DRF-FR-ELTI, DRF-FR-YBOV: a missing test names behaviors of the design in place of
// sides. A part has one of them, and only a check of the code.
#[test]
fn a_missing_test_names_what_has_none() {
    let test_side = {
        let mut out = good();
        out["sides"][2] = json!({ "level": "test", "path": CODE, "quote": "fn end() {}" });
        out
    };
    let held = checked(vec![missing_test(), test_side, missing_test()], None);
    assert_eq!((held.good.len(), held.wrong), (2, 1), "{:?}", held.problems);
    assert!(held.problems[0].contains("one `missing_test`"), "{:?}", held.problems);
    assert_eq!(held.good[0].behaviors.len(), 2);
    assert_eq!(held.good[0].answers.built.work, None, "the answer has no effect");
    let behavior = missing_test()["behaviors"][0].clone();
    for (name, at, value, problem) in [
        ("no behavior", "/behaviors", json!([]), "holds 0"),
        ("21 behaviors", "/behaviors", json!(vec![behavior; 21]), "holds 21"),
        ("a quote that is not there", "/behaviors/1/quote", json!("It ends."), "behavior 2"),
        ("a blank text", "/behaviors/0/text", json!(" "), "blank text"),
        (
            "a text of the code",
            "/behaviors/0",
            json!({ "text": "It ends.", "path": CODE, "quote": "fn end() {}" }),
            "is no specification",
        ),
        ("no work", "/answers/design/work", json!(null), "`work` alone"),
    ] {
        let mut wrong = missing_test();
        *wrong.pointer_mut(at).unwrap() = value;
        let found = checked(vec![wrong], None);
        assert!(found.problems[0].contains(problem), "{name}: {:?}", found.problems);
    }
    let design = checked_in(Area::Design, vec![missing_test()], None);
    assert!(design.problems[0].contains("compares no tests"), "{:?}", design.problems);
    // DRF-FR-HOOL: the default agent reads no code, so a code file is no specification.
    let mut of_code = good();
    of_code["sides"][1] = json!({ "level": "specification", "path": CODE, "quote": "fn end() {}" });
    let design = checked_in(Area::Design, vec![good(), of_code], None);
    assert_eq!((design.good.len(), design.wrong), (1, 1));
    assert!(design.problems[0].contains("is no specification"), "{:?}", design.problems);
}

// GRL-FR-ZWOV, GRL-FR-CUCL: the example answers of the two prompts pass the checks of the
// application, in a project whose files hold what they quote.
#[test]
fn the_examples_of_the_prompts_are_answers_that_hold() {
    let example = |prompt: &str| -> Value {
        let text = prompt.split("```json").nth(1).and_then(|rest| rest.split("```").next());
        serde_json::from_str(text.expect("an example")).expect("the example is JSON")
    };
    let compare = include_str!("../../../../resources/prompts/graduation/drift-compare.md");
    let confirm = include_str!("../../../../resources/prompts/graduation/drift-confirm.md");
    for (name, answer) in [("compare", example(compare)), ("confirm", example(confirm))] {
        let found = read_findings(&answer).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let mut texts: BTreeMap<String, String> = BTreeMap::new();
        for difference in &found.differences {
            let sides = difference.sides.iter().filter_map(Side::quoted);
            let behaviors = difference.behaviors.iter();
            let behaviors =
                behaviors.filter_map(|b| Some((b.path.as_deref()?, b.quote.as_deref()?)));
            for (path, quote) in sides.chain(behaviors) {
                let text = texts.entry(path.to_string()).or_default();
                if !text.contains(quote) {
                    text.push_str(&format!("{quote}\n\n"));
                }
            }
        }
        let project = Project::new();
        let files: Vec<_> = texts.iter().map(|(p, t)| (p.as_str(), Some(t.as_str()))).collect();
        project.commit(0, &files);
        let sources = project.sources(&texts[HLD]);
        let features = BTreeSet::from(["RUN-4".to_string()]);
        let (features, specifications) = (&features, &BTreeSet::new());
        let known =
            Known { area: Area::Built, sources: &sources, features, specifications, plan: None };
        let count = found.differences.len();
        let tested = (name == "confirm").then(|| BTreeSet::from(["1".to_string()]));
        let held = check_findings(found.differences, &known, &BTreeSet::new(), tested.as_ref());
        assert_eq!((held.good.len(), held.problems), (count, vec![]), "{name}");
    }
}

// DRF-FR-TESQ: the application proves the terms of a small difference. The mark of the
// agent alone gives none.
#[test]
fn a_difference_is_small_only_on_its_terms() {
    let small = || {
        let mut out = good();
        (out["kind"], out["minor"]) = (json!("your_call"), json!(true));
        out["sides"] = json!([
            { "level": "hld" },
            { "level": "specification", "path": SPEC, "quote": NEW_TEXT },
            { "level": "code", "path": CODE, "quote": "fn end() {}" },
        ]);
        out["answers"]["built"] = json!({ "label": "No", "consequence": "C.", "work": "Say it." });
        out["recommended"] = json!({ "answer": "built", "reason": "It works." });
        out
    };
    let (_project, sources) = small_project();
    let edit = json!([{ "path": HLD, "old": OLD_TEXT, "new": NEW_TEXT }]);
    let hld = json!({ "level": "hld", "path": HLD, "quote": OLD_TEXT });
    for (name, at, value, kind) in [
        ("each term holds", "/minor", json!(true), Kind::Small),
        ("no mark", "/minor", json!(null), Kind::YourCall),
        ("a promise that is dropped", "/kind", json!("missing_work"), Kind::MissingWork),
        ("the kind of an agent alone", "", json!("small"), Kind::YourCall),
        ("missing work with no mark", "", json!("missing_work"), Kind::MissingWork),
        ("no recommendation", "/recommended", json!(null), Kind::YourCall),
        ("an edit of the HLD", "/answers/built/edits", edit, Kind::YourCall),
        ("the HLD speaks", "/sides/0", hld, Kind::YourCall),
    ] {
        let mut given = small();
        given["answers"]["built"]["edits"] = json!([]);
        if at.is_empty() {
            (given["kind"], given["minor"]) = (value, json!(false));
        } else {
            *given.pointer_mut(at).unwrap() = value;
        }
        let held = checked(vec![given], None);
        let found = held.good.into_iter().next().unwrap_or_else(|| panic!("{:?}", held.problems));
        let found = super::run_side::proved(found, &sources, &mut Default::default);
        assert_eq!(found.kind, kind, "{name}");
    }
}

// DRF-FR-KUOZ: only an edit of a quoted HLD text shows that this text is the old one.
#[test]
fn an_old_text_is_a_quoted_text_of_the_hld_that_the_answer_changes() {
    let (_project, sources) = small_project();
    let hld = || side(Level::Hld, HLD, OLD_TEXT);
    let edit = |old: &str, new: &str| HldEdit {
        path: HLD.into(),
        heading: None,
        old: old.into(),
        new: new.into(),
    };
    let more = format!("{OLD_TEXT} It says why.");
    for (name, sides, edits, expected) in [
        ("the quoted text", vec![hld()], vec![edit(OLD_TEXT, NEW_TEXT)], true),
        ("a part of it", vec![hld()], vec![edit("merges", "keeps")], true),
        ("no edit: a specification is behind", vec![hld()], Vec::new(), false),
        ("a text after it", vec![hld()], vec![edit(OLD_TEXT, &more)], false),
        (
            "no HLD side",
            vec![side(Level::Specification, SPEC, NEW_TEXT)],
            vec![edit(OLD_TEXT, NEW_TEXT)],
            false,
        ),
    ] {
        assert_eq!(changes_quoted_hld(&sources, &sides, &edits), expected, "{name}");
    }

    let project = Project::new();
    let hld = text(OLD_TEXT);
    project.commit(0, &[(HLD, Some(&hld)), (SPEC, Some("Old.\n"))]);
    project.commit(1, &[(SPEC, Some(NEW_TEXT))]);
    let sources = project.sources(&hld);
    for (edits, kind) in
        [(good()["answers"]["built"]["edits"].clone(), Kind::OldText), (json!([]), Kind::YourCall)]
    {
        let mut given = good();
        given["answers"]["built"] =
            json!({ "label": "No", "consequence": "C.", "edits": edits, "work": "Correct it." });
        let found = serde_json::from_value(given).expect("a difference");
        let difference = super::run_side::proved(found, &sources, &mut Default::default);
        assert_eq!((difference.kind, difference.decision.is_some()), (kind, kind == Kind::OldText));
    }
}

// DRF-FR-TYFD: a project below the root of its repository. The agent stands at
// the root of the checkout, so its paths differ from those of the project.
#[test]
fn the_paths_of_a_project_in_a_folder_are_translated() {
    let project = Project::new();
    project.commit(0, &[("app/src/run.rs", Some("fn end() {}\n")), ("other.rs", Some("x\n"))]);
    let repo = project.repo();
    let commit = repo.head().unwrap().target().unwrap();
    let hld = BTreeMap::from([(HLD.to_string(), "Text\n".to_string())]);
    let sources = Sources::new(repo, commit, Path::new("app"), hld);
    assert_eq!(sources.agent_path(CODE), "app/src/run.rs");
    assert_eq!(sources.project_path("app/src/run.rs").as_deref(), Some(CODE));
    assert_eq!(sources.project_path("other.rs"), None, "outside the project");
    assert!(sources.exists(CODE) && sources.text(CODE).is_some() && sources.exists(HLD));
    let found: AgentDifference = serde_json::from_value(missing_test()).unwrap();
    let told = super::input::to_test(&[found], &sources).remove(0);
    assert_eq!(told.behaviors[0].path.as_deref(), Some("app/specs/run.md"));
    // DRF-FR-AUSK: the default agent stands in the project folder.
    let root = crate::fs::RootFs::for_root(project.dir.path());
    root.write_text_atomic("app/other.md", "x\n").unwrap();
    let own = sources.in_worktree(crate::fs::RootFs::for_root(project.dir.path().join("app")));
    assert_eq!(own.project_path(CODE).as_deref(), Some(CODE));
    assert!(own.text(CODE).is_none(), "the file is in the commit alone");
}

// DRF-FR-WIDF: the agent is told each difference that is not settled. A kept one
// whose quote no longer stands in its file is left out, so it comes back.
#[test]
fn the_unsettled_differences_of_earlier_checks_are_known() {
    use super::model::{Cause, DifferenceState as S, DriftFile, StoredCheck};
    let (_project, sources) = small_project();
    let mut file = DriftFile::default();
    file.checks
        .push(StoredCheck { id: "dc0".into(), ..StoredCheck::of_design("Q".into(), Cause::Agent) });
    for (id, state, quote) in [
        ("open", S::Open, NEW_TEXT),
        ("kept", S::Kept, NEW_TEXT),
        ("kept, and changed", S::Kept, "Another text."),
        ("to plan", S::ToPlan, NEW_TEXT),
        ("planned", S::Planned, NEW_TEXT),
        ("decided", S::Decided, NEW_TEXT),
    ] {
        let found = checked(vec![good()], None).good.remove(0);
        let mut found = found.into_difference();
        (found.id, found.state) = (id.to_string(), state);
        found.sides[1].quote = Some(quote.to_string());
        file.checks[0].differences.push(found);
    }
    // DRF-FR-JFGW: a kept missing test comes back when the text of a behavior changed.
    for (id, quote) in [("kept test", NEW_TEXT), ("kept test, and changed", "Another text.")] {
        let mut found = checked(vec![missing_test()], None).good.remove(0).into_difference();
        (found.id, found.state) = (id.to_string(), S::Kept);
        found.behaviors[0].quote = Some(quote.to_string());
        file.checks[0].differences.push(found);
    }
    // Proposed work is known while a proposal for the plan waits, and the plan holds it after.
    let known = |waits: bool| -> Vec<String> {
        let entries = super::input::earlier(&file, &sources, None, waits);
        entries.into_iter().map(|entry| entry.id).collect()
    };
    assert_eq!(known(false), ["open", "kept", "to plan", "kept test"]);
    assert_eq!(known(true), ["open", "kept", "to plan", "planned", "kept test"]);
}

// DRF-FR-WIDF, GRL-FR-NJRS: the agent is told the open items of the plan. An item
// that is merged is none.
#[test]
fn the_open_items_of_the_plan_are_known() {
    use crate::factory::orchestrator::store::{home, update};
    use crate::factory::orchestrator::tests_fake::{flow_harness, FakeEffects};
    let h = flow_harness();
    h.write("docs/HLD.md", "- **A-1 Export.** The author saves the data.\n");
    crate::factory::orchestrator::tests_start_due::ready(&h, &FakeEffects::default());
    update(&home(&h.handle()).unwrap(), |state| {
        state.task_mut("d1").merged = true;
        Ok(())
    })
    .unwrap();
    let plan = super::input::read_plan(&h.handle());
    let open = plan.open_items;
    assert!(!plan.proposal_waits, "no proposal");
    let t1 = open.iter().find(|item| item.id == "t1").expect("an open task");
    assert_eq!((t1.name.as_str(), &*t1.feature_ids), ("T1", &["A-1".to_string()][..]));
    assert!(open.iter().all(|item| item.id != "d1"), "merged: {open:?}");
}
