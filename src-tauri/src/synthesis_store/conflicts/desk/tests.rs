use serde_json::json;

use super::*;
use crate::synthesis_store::conflicts::pieces::PieceKind;
use crate::synthesis_store::shares::{commit_shared, Shares};
use crate::synthesis_store::sync::tests::{book_of, colleague_does, with_store, write_in};
use crate::synthesis_store::sync::{commit_all, push_step, PushEnd};
use crate::synthesis_store::tests::{add_bare_remote, World};

const ID: &str = "18f0a1b2c3d-0001-00c0ffee";
const TASK: &str = ".synthesis/drafts/Core/18f0a1b2c3d-0001-00c0ffee";
const PLAN: &str = ".synthesis/plan.flow";
const SETTINGS: &str = ".synthesis/project.toml";

/// This computer, after a colleague and this person changed the same files.
struct Two {
    world: World,
    dir: std::path::PathBuf,
    bare: std::path::PathBuf,
}

type Files<'a> = &'a [(&'a str, &'a str)];

fn put(dir: &std::path::Path, files: Files<'_>) {
    for (path, text) in files {
        match *text {
            // An empty text is a file that goes.
            "" => std::fs::remove_file(dir.join(path)).unwrap(),
            text => write_in(dir, path, text),
        }
    }
}

impl Two {
    fn new(base: Files<'_>, theirs: Files<'_>, mine: Files<'_>) -> Two {
        let (world, dir) = with_store();
        let bare = add_bare_remote(&world.repo(), world.dir.path());
        let two = Two { world, dir, bare };
        put(&two.dir, base);
        two.share();
        colleague_does(&two.bare, two.world.dir.path(), |clone| put(clone, theirs));
        put(&two.dir, mine);
        two
    }

    /// The same, where this person shared the change too.
    fn shared(base: Files<'_>, theirs: Files<'_>, mine: Files<'_>) -> Two {
        let two = Two::new(base, theirs, mine);
        two.share();
        two
    }

    fn share(&self) {
        commit_all(&repo::open_store(&self.dir).unwrap()).unwrap();
        self.push();
    }

    fn push(&self) {
        assert_eq!(push_step(&self.dir, "origin", None, &book_of(&self.dir)), PushEnd::Synced);
    }

    fn desk(&self) -> Desk {
        let repo = repo::open_store(&self.dir).unwrap();
        Desk { book: book_of(&self.dir), repo, offset: String::new() }
    }

    /// Commit and push what a call wrote, as the background thread does.
    fn send(&self, written: Written) {
        let mut shares = Shares::default();
        shares.decide(written.marks);
        written.tasks.into_iter().for_each(|id| shares.add(id));
        commit_shared(&repo::open_store(&self.dir).unwrap(), &shares).unwrap();
        self.push();
    }

    fn here(&self, path: &str) -> Option<String> {
        std::fs::read_to_string(self.dir.join(path)).ok()
    }

    fn there(&self, path: &str) -> Option<String> {
        let bare = Repository::open_bare(&self.bare).unwrap();
        let tree = bare.find_reference("refs/heads/synthesis").unwrap().peel_to_tree().unwrap();
        let blob = bare.find_blob(tree.get_path(std::path::Path::new(path)).ok()?.id()).unwrap();
        Some(String::from_utf8(blob.content().to_vec()).unwrap())
    }
}

fn answer(conflict: &Conflict, answer: Use, text: Option<&str>) -> Decision {
    Decision {
        id: conflict.id.clone(),
        answer,
        text: text.map(str::to_string),
        seen: conflict.in_use.value.clone(),
    }
}

fn record(name: &str, status: &str) -> String {
    format!("id = \"{ID}\"\nname = \"{name}\"\npromptPath = \"{name}.md\"\nstatus = \"{status}\"\ncreatedAt = \"2026-01-01T00:00:00Z\"\nupdatedAt = \"2026-01-01T00:00:00Z\"\n")
}

fn plan(due: Option<&str>) -> String {
    let mut item = json!({ "id": "f1", "kind": "milestone", "name": "Refunds" });
    if let Some(due) = due {
        item["due"] = json!(due);
    }
    json!({ "version": 3, "items": [item], "edges": [] }).to_string()
}

// CFR-FR-QECI, CFR-FR-YCUT, CFR-FR-HJGR: for each kind of data, the waiting version takes
// the place of the other one, everybody gets it, and an undo puts the first one back.
#[test]
fn an_answer_is_written_shared_and_undone() {
    let text = format!("{TASK}/files/Refunds.md");
    let other = format!("{TASK}/files/Parts.md");
    let rec = format!("{TASK}/draft.toml");
    let base = record("Refunds", "active");
    let image = format!("{TASK}/files/images/a.png");
    let task: Vec<(&str, &str)> = vec![(&rec, &base), (&text, "# T\n\nA\n\nB\n"), (&image, "x")];
    let note = ".synthesis/notes/n1.toml";
    let noted = |body: &str| format!("id = \"n1\"\nbody = \"{body}\"\n");
    let (n0, n1, n2) = (noted("a"), noted("mine"), noted("theirs"));
    let (p0, p1, p2) = (plan(None), plan(Some("2027-02-28")), plan(Some("2027-03-15")));
    let mine_name = record("Parts", "active");
    let their_name = record("Money", "active");
    let money = format!("{TASK}/files/Money.md");
    for (case, base, theirs, mine, shown, theirs_text, mine_text) in [
        (
            "a date of the plan",
            vec![(PLAN, p0.as_str())],
            vec![(PLAN, p2.as_str())],
            vec![(PLAN, p1.as_str())],
            PLAN,
            "2027-03-15",
            "2027-02-28",
        ),
        (
            "a setting",
            vec![(SETTINGS, "runs = 4\nb = 1\n")],
            vec![(SETTINGS, "runs = 2\nb = 1\n")],
            vec![(SETTINGS, "runs = 6\nb = 1\n")],
            SETTINGS,
            "runs = 2",
            "runs = 6",
        ),
        ("a note", vec![(note, &n0)], vec![(note, &n2)], vec![(note, &n1)], note, "theirs", "mine"),
        (
            "a passage",
            task.clone(),
            vec![(&text, "# T\n\nA2\n\nB\n")],
            vec![(&text, "# T\n\nA1\n\nB\n\nC\n")],
            &text,
            "# T\n\nA2\n\nB\n\nC\n",
            "# T\n\nA1\n\nB\n\nC\n",
        ),
        (
            "an image",
            task.clone(),
            vec![(&image, "theirs")],
            vec![(&image, "mine")],
            &image,
            "theirs",
            "mine",
        ),
        (
            "a file that nobody knows",
            vec![("odd.txt", "a\n")],
            vec![("odd.txt", "theirs\n")],
            vec![("odd.txt", "mine\n")],
            "odd.txt",
            "theirs",
            "mine",
        ),
        (
            "a name",
            task.clone(),
            vec![(&rec, &their_name), (&text, ""), (&money, "# T\n\nA\n\nB\n")],
            vec![(&rec, &mine_name), (&text, ""), (&other, "# T\n\nA\n\nB\n")],
            &rec,
            "name = \"Money\"",
            "name = \"Parts\"",
        ),
    ] {
        let two = Two::shared(&base, &theirs, &mine);
        let desk = two.desk();
        let list = desk.list().unwrap();
        let [conflict] = &list.conflicts[..] else { panic!("{case}: {list:?}") };
        let is = |text: &str| {
            let (here, there) = (two.here(shown).unwrap(), two.there(shown).unwrap());
            assert!(here.contains(text), "{case}: {here}");
            assert_eq!(here, there, "{case}");
        };
        is(theirs_text);

        let (outcome, written) = desk.decide(vec![answer(conflict, Use::Waiting, None)]).unwrap();
        assert_eq!((outcome.renewed, outcome.refused), (vec![], vec![]), "{case}");
        assert_eq!(
            outcome.list.conflicts[0].decision.as_ref().unwrap().answer,
            Use::Waiting,
            "{case}"
        );
        two.send(written);
        is(mine_text);
        // A later look at the files keeps the decided row.
        assert_eq!(desk.list().unwrap().conflicts.len(), 1, "{case}");

        let (outcome, written) = desk.undo(&conflict.id).unwrap();
        assert_eq!(outcome.renewed, Vec::<String>::new(), "{case}");
        assert!(outcome.list.conflicts[0].is_open(), "{case}");
        two.send(written);
        is(theirs_text);
    }
}

// CFR-FR-HESI, CFR-FR-QECI: a thing that one side removed can stay or go.
#[test]
fn a_removed_thing_can_stay_or_go() {
    let text = format!("{TASK}/files/Refunds.md");
    let rec = format!("{TASK}/draft.toml");
    let base = record("Refunds", "active");
    let task: Vec<(&str, &str)> = vec![(&rec, &base), (&text, "# T\n\nA\n")];
    let gone: Vec<(&str, &str)> = vec![(&rec, ""), (&text, "")];
    let edited: Vec<(&str, &str)> = vec![(&text, "# T\n\nA2\n")];
    for (case, theirs, mine, in_use_text) in [
        ("they deleted it", &gone, &edited, None),
        ("I deleted it", &edited, &gone, Some("# T\n\nA2\n")),
    ] {
        let two = Two::shared(&task, theirs, mine);
        let desk = two.desk();
        let conflict = desk.list().unwrap().conflicts.remove(0);
        assert_eq!(
            (conflict.piece.kind, conflict.unit.name.as_str()),
            (PieceKind::Presence, "Refunds"),
            "{case}"
        );
        assert_eq!(two.here(&text).as_deref(), in_use_text, "{case}");
        two.send(desk.decide(vec![answer(&conflict, Use::Waiting, None)]).unwrap().1);
        let expected = if in_use_text.is_some() { None } else { Some("# T\n\nA2\n") };
        assert_eq!(two.here(&text).as_deref(), expected, "{case}");
        assert_eq!(two.there(&text).as_deref(), expected, "{case}");
        two.send(desk.undo(&conflict.id).unwrap().1);
        assert_eq!(two.there(&text).as_deref(), in_use_text, "{case}");
    }
}

// CFR-FR-QECI, CFR-FR-UMFR, CFR-FR-IERM: a value of the author, a value that does not
// fit, a value that changed in the meantime, and an answer to nothing.
#[test]
fn an_answer_that_cannot_be_written_changes_nothing() {
    let settings = |runs: &str| format!("runs = {runs}\n");
    let (s0, s1, s2) = (settings("4"), settings("6"), settings("2"));
    let (p0, p1, p2) = (plan(None), plan(Some("2027-02-28")), plan(Some("2027-03-15")));
    let two = Two::shared(
        &[(SETTINGS, &s0), (PLAN, &p0)],
        &[(SETTINGS, &s2), (PLAN, &p2)],
        &[(SETTINGS, &s1), (PLAN, &p1)],
    );
    let desk = two.desk();
    let list = desk.list().unwrap();
    let of = |kind: UnitKind| list.conflicts.iter().find(|c| c.unit.kind == kind).unwrap();
    let (runs, due) = (of(UnitKind::Setting), of(UnitKind::Plan));
    // The view shows the names of the plan.
    assert_eq!(list.plan[0].name, "Refunds");
    let missing = Decision { id: "no".into(), ..answer(runs, Use::Waiting, None) };
    let (outcome, _) = desk
        .decide(vec![
            missing,
            answer(due, Use::Text, Some("soon")),
            answer(runs, Use::Text, Some("many")),
        ])
        .unwrap();
    let reasons: Vec<&str> = outcome.refused.iter().map(|r| r.reason.as_str()).collect();
    let invalid = crate::synthesis_store::conflicts::disk::ERR_INVALID;
    assert_eq!(reasons, [ERR_UNKNOWN, invalid, invalid]);
    assert_eq!(two.here(SETTINGS), Some(s2.clone()));

    // One of two answers is about a value that is not there any more.
    write_in(&two.dir, SETTINGS, "runs = 3\n");
    let (outcome, _) = desk
        .decide(vec![answer(runs, Use::Waiting, None), answer(due, Use::Text, Some("2027-03-01"))])
        .unwrap();
    assert_eq!(outcome.renewed, std::slice::from_ref(&runs.id));
    assert_eq!(two.here(SETTINGS).as_deref(), Some("runs = 3\n"));
    assert!(two.here(PLAN).unwrap().contains("2027-03-01"));
    let now = outcome.list.conflicts.iter().find(|c| c.id == runs.id).unwrap();
    assert_eq!((now.is_open(), &now.in_use.value), (true, &Some(json!(3))));
    let (_, written) = desk.decide(vec![answer(now, Use::Text, Some("5"))]).unwrap();
    assert!(written.any);
    assert_eq!(two.here(SETTINGS).as_deref(), Some("runs = 5\n"));

    // CFR-FR-CNKG.
    assert_eq!(desk.close().unwrap().conflicts, []);
}

// CFR-FR-HJGR: somebody brings the waiting value into use, so nothing is to decide.
#[test]
fn a_conflict_closes_when_the_waiting_value_comes_into_use() {
    let two = Two::shared(
        &[(SETTINGS, "runs = 4\n")],
        &[(SETTINGS, "runs = 2\n")],
        &[(SETTINGS, "runs = 6\n")],
    );
    let desk = two.desk();
    assert_eq!(desk.list().unwrap().conflicts.len(), 1);
    write_in(&two.dir, SETTINGS, "runs = 6\n");
    assert_eq!(desk.list().unwrap().conflicts, []);
}

// CFR-FR-GNVQ, CFR-FR-SEBT: an answer about a task that is not shared changes the text
// on this computer alone.
#[test]
fn an_answer_about_a_held_task_shares_nothing() {
    let text = format!("{TASK}/files/Refunds.md");
    let rec = format!("{TASK}/draft.toml");
    let base = record("Refunds", "active");
    let two = Two::new(
        &[(&rec, &base), (&text, "# T\n\nA\n\nB\n")],
        &[(&text, "# T2\n\nA2\n\nB\n")],
        &[(&text, "# T\n\nA1\n\nB\n")],
    );
    commit_shared(&repo::open_store(&two.dir).unwrap(), &Shares::default()).unwrap();
    crate::synthesis_store::repo::fetch_branch(
        &repo::open_store(&two.dir).unwrap(),
        "origin",
        None,
    )
    .unwrap();
    let store = repo::open_store(&two.dir).unwrap();
    crate::synthesis_store::sync::join_remote(&store, "origin", &book_of(&two.dir)).unwrap();
    // The title came, and the passage keeps the words of the author.
    assert_eq!(two.here(&text).as_deref(), Some("# T2\n\nA1\n\nB\n"));
    let desk = two.desk();
    let conflict = desk.list().unwrap().conflicts.remove(0);
    assert!(!conflict.shared && conflict.in_use.you && conflict.waiting.by == "Colleague");
    let (_, written) = desk.decide(vec![answer(&conflict, Use::Text, Some("A1 and A2"))]).unwrap();
    assert_eq!(written, Written::default());
    assert_eq!(two.here(&text).as_deref(), Some("# T2\n\nA1 and A2\n\nB\n"));
    assert_eq!(two.there(&text).as_deref(), Some("# T2\n\nA2\n\nB\n"));
}

// CFR-FR-CNTL: the person whose shared value was replaced gets a notice, one time.
#[test]
fn a_replaced_value_makes_a_notice_for_the_person_who_shared_it() {
    let two = Two::shared(
        &[(SETTINGS, "runs = 4\n")],
        &[(SETTINGS, "runs = 2\n")],
        &[(SETTINGS, "runs = 6\n")],
    );
    // The colleague is another computer with the application.
    let clone_dir = two.world.dir.path().join("colleague");
    let clone = Repository::open(&clone_dir).unwrap();
    let there = book_of(&two.world.base.join("colleague/sy/one"));
    let desk = two.desk();
    let conflict = desk.list().unwrap().conflicts.remove(0);
    two.send(desk.decide(vec![answer(&conflict, Use::Waiting, None)]).unwrap().1);

    clone
        .find_remote("origin")
        .unwrap()
        .fetch(&["+refs/heads/synthesis:refs/remotes/origin/synthesis"], None, None)
        .unwrap();
    for _ in 0..2 {
        crate::synthesis_store::sync::join_remote(&clone, "origin", &there).unwrap();
    }
    let ledger = there.read().unwrap();
    let [notice] = &ledger.notices[..] else { panic!("{ledger:?}") };
    assert_eq!((&notice.was.value, &notice.now.value), (&Some(json!(2)), &Some(json!(6))));
    assert_eq!(notice.piece.key, ["runs"]);
    assert_eq!((ledger.notices_in(""), ledger.notices_in("server")), (1, 0));
    assert_ne!(notice.now.by, "Colleague");
    assert_eq!(ledger.conflicts, []);
    // Nobody here gets a notice of an own decision.
    assert_eq!(desk.list().unwrap().notices, []);
}

// PST-FR-XJVD: a save of the open Map after a change of a colleague came. The shared
// value stays, and the one of the author waits. An own change of the file loses to the
// screen.
#[test]
fn a_save_of_the_map_never_drops_the_value_of_a_colleague() {
    let (base, theirs, mine) = (plan(None), plan(Some("2027-03-15")), plan(Some("2027-02-28")));
    let two = Two::new(&[(PLAN, &base)], &[(PLAN, &theirs)], &[]);
    two.share();
    let store = repo::open_store(&two.dir).unwrap();
    crate::synthesis_store::repo::fetch_branch(&store, "origin", None).unwrap();
    crate::synthesis_store::sync::join_remote(&store, "origin", &book_of(&two.dir)).unwrap();
    let desk = two.desk();
    let there = two.here(PLAN).unwrap();
    let saved = super::super::saved::join_plan(&desk, &base, &mine, &there);
    assert_eq!(saved.conflicts, 1);
    assert!(saved.text.contains("2027-03-15"));
    let conflict = desk.list().unwrap().conflicts.remove(0);
    assert_eq!(
        (conflict.in_use.by.as_str(), &conflict.waiting.value),
        ("Colleague", &Some(json!("2027-02-28")))
    );

    desk.decide(vec![answer(&conflict, Use::InUse, None)]).unwrap();
    let own = plan(Some("2027-01-01"));
    let saved = super::super::saved::join_plan(&desk, &there, &mine, &own);
    assert_eq!((saved.conflicts, saved.text.contains("2027-02-28")), (0, true));
}
