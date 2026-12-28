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
    let settings = |runs: &str| format!("retryBudget = {runs}\n");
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
    write_in(&two.dir, SETTINGS, "retryBudget = 3\n");
    let (outcome, _) = desk
        .decide(vec![answer(runs, Use::Waiting, None), answer(due, Use::Text, Some("2027-03-01"))])
        .unwrap();
    assert_eq!(outcome.renewed, std::slice::from_ref(&runs.id));
    assert_eq!(two.here(SETTINGS).as_deref(), Some("retryBudget = 3\n"));
    assert!(two.here(PLAN).unwrap().contains("2027-03-01"));
    let now = outcome.list.conflicts.iter().find(|c| c.id == runs.id).unwrap();
    assert_eq!((now.is_open(), &now.in_use.value), (true, &Some(json!(3))));
    let (_, written) = desk.decide(vec![answer(now, Use::Text, Some("5"))]).unwrap();
    assert!(written.any);
    assert_eq!(two.here(SETTINGS).as_deref(), Some("retryBudget = 5\n"));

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

impl Two {
    /// The colleague changes more, from a new clone, and this computer syncs.
    fn colleague_again(&self, name: &str, files: Files<'_>) {
        colleague_does(&self.bare, &self.world.dir.path().join(name), |clone| put(clone, files));
        self.share();
    }

    fn change(&self, change: impl FnOnce(&Disk<'_>, &mut Ledger)) {
        let desk = self.desk();
        let disk = desk.disk().unwrap();
        desk.book
            .change(|ledger| {
                change(&disk, ledger);
                Ok(())
            })
            .unwrap();
    }

    /// The versions that wait or are in use in the list.
    fn values(&self) -> Vec<(Option<Value>, Option<Value>)> {
        let list = self.desk().list().unwrap();
        list.conflicts.into_iter().map(|c| (c.in_use.value, c.waiting.value)).collect()
    }
}

/// The record and the text of a task.
fn task_files(name: &str, status: &str, text: &str) -> [(String, String); 2] {
    [
        (format!("{TASK}/draft.toml"), record("Refunds", status).replacen("Refunds", name, 1)),
        (format!("{TASK}/files/Refunds.md"), text.to_string()),
    ]
}

fn borrowed(files: &[(String, String)]) -> Vec<(&str, &str)> {
    files.iter().map(|(path, text)| (path.as_str(), text.as_str())).collect()
}

// CFR-FR-GLLW, CFR-FR-GNVQ, CFR-FR-GUGD: a colleague implements a task while this person
// has edits that are not shared. The implemented text is in use, and the edits wait.
#[test]
fn an_implementation_by_a_colleague_keeps_the_edits_that_are_not_shared() {
    let base = task_files("Refunds", "active", "# T\n\nA\n");
    let built = task_files("Refunds", "graduated", "# T\n\nA\n");
    let edited = task_files("Refunds", "active", "# T\n\nMine\n");
    let two = Two::new(&borrowed(&base), &borrowed(&built), &borrowed(&edited));
    commit_shared(&repo::open_store(&two.dir).unwrap(), &Shares::default()).unwrap();
    two.push();
    for _ in 0..2 {
        assert_eq!(two.here(&base[1].0).as_deref(), Some("# T\n\nA\n"));
        assert_eq!(two.values(), [(Some(json!("# T\n\nA\n")), Some(json!("# T\n\nMine\n")))]);
        two.push();
    }
}

// CFR-FR-SEBT: the task has other edits that are not shared. The decision stays here with
// them, and the list says so. Without such edits the decision is shared.
#[test]
fn a_decision_never_shares_the_other_edits_of_a_task() {
    let base = task_files("Refunds", "active", "# T\n\nA\n");
    let theirs = task_files("Partial refunds", "active", "# T\n\nA\n");
    let mine = task_files("Refunds in parts", "active", "# T\n\nA\n");
    for has_edits in [false, true] {
        let two = Two::shared(&borrowed(&base), &borrowed(&theirs), &borrowed(&mine));
        if has_edits {
            write_in(&two.dir, &base[1].0, "# T\n\nNot ready\n");
        }
        let conflict = two.desk().list().unwrap().conflicts.remove(0);
        assert_eq!((conflict.shared, conflict.held), (true, has_edits));
        let (_, written) = two.desk().decide(vec![answer(&conflict, Use::Waiting, None)]).unwrap();
        assert_eq!((written.any, written.tasks.len()), (!has_edits, 0), "it is in a commit");
        two.send(written);
        let record = two.there(&base[0].0).unwrap();
        assert_eq!(record.contains("Refunds in parts"), !has_edits);
        assert!(two.here(&base[0].0).unwrap().contains("Refunds in parts"));
    }
}

// CFR-FR-QECI, CFR-FR-YCUT: two passages of one text get their answers in one call. An undo
// of the first one leaves the second one.
#[test]
fn two_answers_about_one_text_stand_each_in_its_place() {
    let text =
        |a: &str, b: &str| task_files("Refunds", "active", &format!("# T\n\n{a}\n\nM\n\n{b}\n"));
    let (base, theirs, mine) = (text("A", "B"), text("A1", "B1"), text("A2\nA3", "B2"));
    let two = Two::shared(&borrowed(&base), &borrowed(&theirs), &borrowed(&mine));
    let desk = two.desk();
    let list = desk.list().unwrap().conflicts;
    assert_eq!(list.len(), 2);
    let both = list.iter().map(|c| answer(c, Use::Waiting, None)).collect();
    let (outcome, written) = desk.decide(both).unwrap();
    assert_eq!((outcome.refused.len(), outcome.renewed.len()), (0, 0));
    two.send(written);
    assert_eq!(two.there(&base[1].0).as_deref(), Some("# T\n\nA2\nA3\n\nM\n\nB2\n"));
    two.send(desk.undo(&list[0].id).unwrap().1);
    assert_eq!(two.there(&base[1].0).as_deref(), Some("# T\n\nA1\n\nM\n\nB2\n"));
}

// CFR-FR-HJGR, CFR-FR-GUGD: later joins. A new value of the colleague comes into the open
// conflict. A new value of this person does not take the place of the one that waits.
#[test]
fn a_later_join_changes_the_value_in_use_and_drops_nothing() {
    let two = Two::shared(
        &[(SETTINGS, "runs = 4\n")],
        &[(SETTINGS, "runs = 2\n")],
        &[(SETTINGS, "runs = 6\n")],
    );
    two.colleague_again("a", &[(SETTINGS, "runs = 3\n")]);
    assert_eq!(two.values(), [(Some(json!(3)), Some(json!(6)))]);
    write_in(&two.dir, SETTINGS, "runs = 8\n");
    two.colleague_again("b", &[(SETTINGS, "runs = 5\n")]);
    let both = [(Some(json!(5)), Some(json!(6))), (Some(json!(5)), Some(json!(8)))];
    assert_eq!(two.values(), both);
}

// CFR-FR-GUGD, CFR-FR-DZHJ: the application stopped after it wrote the file and before it
// wrote the list, or the other way round.
#[test]
fn a_stop_in_the_middle_loses_no_version() {
    // A share: the value of the remote is in the file already.
    let base = task_files("Refunds", "active", "# T\n\nA\n");
    let theirs = task_files("Refunds", "active", "# T\n\nTheirs\n");
    let mine = task_files("Refunds", "active", "# T\n\nMine\n");
    for by_share in [false, true] {
        let two = Two::new(&borrowed(&base), &borrowed(&theirs), &borrowed(&mine));
        commit_shared(&repo::open_store(&two.dir).unwrap(), &Shares::default()).unwrap();
        two.push();
        assert_eq!(two.values(), [(Some(json!("Mine\n")), Some(json!("Theirs\n")))]);
        write_in(&two.dir, &base[1].0, "# T\n\nTheirs\n");
        if by_share {
            two.change(|disk, ledger| {
                super::super::arrive::give_way(disk, &mut ledger.conflicts[0]).unwrap()
            });
        }
        assert_eq!(two.values(), [(Some(json!("Theirs\n")), Some(json!("Mine\n")))]);
    }
    // A join: the list has the conflict, and the file has the value of this computer.
    let two = Two::shared(
        &[(SETTINGS, "runs = 4\n")],
        &[(SETTINGS, "runs = 2\n")],
        &[(SETTINGS, "runs = 6\n")],
    );
    two.change(|_, ledger| ledger.conflicts[0].settling = true);
    assert_eq!(two.values(), [], "nobody sees it before the join ends");
    two.change(super::super::arrive::settle);
    assert_eq!(two.values().len(), 1, "the join had ended");
    write_in(&two.dir, SETTINGS, "runs = 6\n");
    two.change(|disk, ledger| {
        ledger.conflicts[0].settling = true;
        super::super::arrive::settle(disk, ledger);
        assert_eq!(ledger.conflicts, [], "the next join finds it again");
    });
}

// CFR-FR-YDQW: a record of a newer build stays and hides no other one. A file that is no
// list is set aside.
#[test]
fn a_list_that_this_build_cannot_read_stops_nothing() {
    let two = Two::shared(
        &[(SETTINGS, "runs = 4\n")],
        &[(SETTINGS, "runs = 2\n")],
        &[(SETTINGS, "runs = 6\n")],
    );
    let path = two.dir.ancestors().nth(2).unwrap().join("machine/conflicts.json");
    let mut stored: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let later = json!({ "id": "x", "piece": { "kind": "hologram" } });
    stored["conflicts"].as_array_mut().unwrap().insert(0, later.clone());
    std::fs::write(&path, stored.to_string()).unwrap();
    let conflict = two.desk().list().unwrap().conflicts.remove(0);
    two.desk().decide(vec![answer(&conflict, Use::Waiting, None)]).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let stored: Value = serde_json::from_str(&text).unwrap();
    assert!(stored["conflicts"].as_array().unwrap().contains(&later), "{text}");

    std::fs::write(&path, "{").unwrap();
    assert_eq!(two.values(), []);
    assert_eq!(std::fs::read_to_string(path.with_file_name("conflicts.broken.json")).unwrap(), "{");
    two.colleague_again("a", &[(SETTINGS, "runs = 7\n")]);
}

// CFP-FR-SQJW, CFR-FR-UMFR: what the author can type, by the two versions and the key.
#[test]
fn a_typed_value_has_the_form_of_the_two_versions() {
    let two = Two::shared(
        &[(SETTINGS, "runs = 4\n")],
        &[(SETTINGS, "runs = 2\n")],
        &[(SETTINGS, "runs = 6\n")],
    );
    let conflict = two.desk().list().unwrap().conflicts.remove(0);
    let bad = Err(super::super::disk::ERR_INVALID.to_string());
    for (kind, key, value, text, result) in [
        (PieceKind::Value, "retryBudget", json!(2), " 5 ", Ok(json!(5))),
        (PieceKind::Value, "retryBudget", json!(2), "50", bad.clone()),
        (PieceKind::Value, "retryBudget", json!(2), "5.5", bad.clone()),
        (PieceKind::Value, "graduationTotalTimeLimitMs", json!(2), "1800001", bad.clone()),
        (PieceKind::Value, "aKeyThatNobodyKnows", json!(2), "5", bad.clone()),
        (PieceKind::Value, "on", json!(true), "true", bad.clone()),
        (PieceKind::Value, "status", json!("active"), "done", bad.clone()),
        (PieceKind::Value, "name", json!("A"), "B ", Ok(json!("B"))),
        (PieceKind::Value, "name", json!("A"), " ", bad.clone()),
        (PieceKind::Text, "body", json!("A"), "B\n", Ok(json!("B\n"))),
        (PieceKind::Place, "folder", json!("A"), "../B", bad.clone()),
    ] {
        let mut conflict = conflict.clone();
        conflict.piece = super::super::pieces::Piece::new(kind, &[key]);
        conflict.in_use.value = Some(value);
        conflict.waiting.value = None;
        assert_eq!(typed(Some(text), &conflict), result, "{key} {text}");
    }
}

// CFR-FR-UMFR, CFR-FR-LTQC: a file that cannot be read cannot be selected.
#[test]
fn a_whole_file_that_is_not_valid_is_refused() {
    let two = Two::shared(
        &[(SETTINGS, "runs = 4\n")],
        &[(SETTINGS, "runs = 2\n")],
        &[(SETTINGS, "runs = = 6\n")],
    );
    let conflict = two.desk().list().unwrap().conflicts.remove(0);
    assert_eq!(conflict.piece.kind, PieceKind::File);
    let (outcome, _) = two.desk().decide(vec![answer(&conflict, Use::Waiting, None)]).unwrap();
    assert_eq!(outcome.refused[0].reason, super::super::disk::ERR_INVALID);
    assert_eq!(two.here(SETTINGS).as_deref(), Some("runs = 2\n"));
}

// PST-FR-XJVD: the newest commit of the plan is of this person, and an older one of the
// colleague changed the value that the open Map has too.
#[test]
fn a_save_of_the_map_reads_the_author_of_each_value() {
    let plan = |name: &str, due: &str| {
        json!({ "version": 3, "edges": [], "items": [
            { "id": "f1", "kind": "milestone", "name": name, "due": due },
        ] })
        .to_string()
    };
    let (base, theirs) = (plan("Beta", "2027-01-01"), plan("Release", "2027-01-01"));
    let two = Two::new(&[(PLAN, &base)], &[(PLAN, &theirs)], &[]);
    two.share();
    two.colleague_again("again", &[(".synthesis/notes/n1.toml", "body = \"x\"\n")]);
    let there = plan("Release", "2027-02-02");
    write_in(&two.dir, PLAN, &there);
    two.share();
    let screen = plan("Beta 1", "2027-03-03");
    let saved = super::super::saved::join_plan(&two.desk(), &base, &screen, &there);
    assert_eq!(saved.conflicts, 1);
    assert!(saved.text.contains("Release") && saved.text.contains("2027-03-03"), "{}", saved.text);
    assert_eq!(two.values(), [(Some(json!("Release")), Some(json!("Beta 1")))]);
}

// CFR-FR-DZHJ, SBY-FR-OBYW: the author deleted a task that has a conflict. The share of
// other work goes on, and the conflict goes with the task.
#[test]
fn a_deleted_task_with_a_conflict_stops_no_share() {
    let base = task_files("Refunds", "active", "# T\n\nA\n");
    let theirs = task_files("Refunds", "active", "# T\n\nTheirs\n");
    let mine = task_files("Refunds", "active", "# T\n\nMine\n");
    let two = Two::new(&borrowed(&base), &borrowed(&theirs), &borrowed(&mine));
    commit_shared(&repo::open_store(&two.dir).unwrap(), &Shares::default()).unwrap();
    two.push();
    assert_eq!(two.values().len(), 1);
    std::fs::remove_dir_all(two.dir.join(TASK)).unwrap();
    let other = TASK.replace("0001-00c0ffee", "0002-00c0ffee");
    write_in(&two.dir, &format!("{other}/draft.toml"), "name = 'x'\n");
    let note = ".synthesis/notes/n1.toml";
    write_in(&two.dir, note, "body = \"x\"\n");
    let mut shares = Shares::default();
    shares.add_all();
    crate::synthesis_store::sync::commit_pass(
        &repo::open_store(&two.dir).unwrap(),
        &shares,
        &book_of(&two.dir),
    )
    .unwrap();
    two.push();
    assert!(two.there(&format!("{other}/draft.toml")).is_some() && two.there(note).is_some());
    assert_eq!((two.there(&base[0].0), two.values().len()), (None, 0));
}

// CFR-FR-IERM, CFR-FR-YCUT: the presence of a task is that of its text. An answer about an
// older text is refused, and an undo brings back the newest one.
#[test]
fn a_deletion_is_about_the_text_that_the_author_saw() {
    let text = |text: &str| task_files("Refunds", "active", &format!("# T\n\n{text}\n"));
    let (base, second, third) = (text("A"), text("A2"), text("A3"));
    let gone: Vec<(&str, &str)> = base.iter().map(|(path, _)| (path.as_str(), "")).collect();
    let two = Two::shared(&borrowed(&base), &borrowed(&second), &gone);
    let old = two.desk().list().unwrap().conflicts.remove(0);
    two.colleague_again("again", &borrowed(&third));
    let (outcome, _) = two.desk().decide(vec![answer(&old, Use::Waiting, None)]).unwrap();
    assert_eq!(outcome.renewed, std::slice::from_ref(&old.id));
    let now = two.desk().list().unwrap().conflicts.remove(0);
    let (outcome, written) = two.desk().decide(vec![answer(&now, Use::Waiting, None)]).unwrap();
    assert_eq!(outcome.renewed, [] as [String; 0]);
    two.send(written);
    assert_eq!(two.there(&base[1].0), None);
    two.send(two.desk().undo(&now.id).unwrap().1);
    assert_eq!(two.there(&base[1].0).as_deref(), Some("# T\n\nA3\n"));
}

// CFR-FR-HESI, CFR-FR-YCUT: this person removed an item with a link and an item below it,
// and the colleague renamed it. All of it stays until the answer, and goes and comes
// back together.
#[test]
fn an_item_of_the_plan_goes_and_comes_with_its_links_and_its_items() {
    let plan = |name: &str, all: bool| {
        let mut items = vec![json!({ "id": "f1", "kind": "feature", "name": "F1" })];
        let mut edges = Vec::new();
        if all {
            items.push(json!({ "id": "f2", "kind": "feature", "name": name }));
            items.push(json!({ "id": "t1", "kind": "task", "name": "T", "parentId": "f2" }));
            edges.push(json!({ "id": "e1", "from": "f1", "to": "f2", "type": "blocks" }));
        }
        json!({ "version": 3, "items": items, "edges": edges }).to_string()
    };
    let has_all = |text: Option<String>| {
        let text = text.unwrap();
        (text.contains("Renamed"), text.contains("\"t1\""), text.contains("\"e1\""))
    };
    let (base, theirs, mine) = (plan("F2", true), plan("Renamed", true), plan("", false));
    let two = Two::shared(&[(PLAN, &base)], &[(PLAN, &theirs)], &[(PLAN, &mine)]);
    assert_eq!(has_all(two.there(PLAN)), (true, true, true));
    let list = two.desk().list().unwrap().conflicts;
    assert_eq!((list.len(), list[0].piece.kind), (1, PieceKind::Presence));
    let (outcome, written) = two.desk().decide(vec![answer(&list[0], Use::Waiting, None)]).unwrap();
    assert_eq!((outcome.refused.len(), outcome.renewed.len()), (0, 0));
    two.send(written);
    assert_eq!(has_all(two.there(PLAN)), (false, false, false));
    two.send(two.desk().undo(&list[0].id).unwrap().1);
    assert_eq!(has_all(two.there(PLAN)), (true, true, true));
}

// CFR-FR-QECI, CFR-FR-IFHX: a list of records is one value, and each side of it can be taken.
#[test]
fn a_list_of_records_can_be_taken() {
    let of = |name: &str| {
        format!("[[factory.components]]\nid = \"a\"\nname = \"{name}\"\npaths = [\"x\"]\n")
    };
    let two =
        Two::shared(&[(SETTINGS, &of("A"))], &[(SETTINGS, &of("B"))], &[(SETTINGS, &of("C"))]);
    let conflict = two.desk().list().unwrap().conflicts.remove(0);
    let (outcome, written) =
        two.desk().decide(vec![answer(&conflict, Use::Waiting, None)]).unwrap();
    assert_eq!(outcome.refused.len(), 0);
    two.send(written);
    let now: toml::Table = toml::from_str(&two.there(SETTINGS).unwrap()).unwrap();
    assert_eq!(now, toml::from_str::<toml::Table>(&of("C")).unwrap());
}

// CFR-FR-GLLW: no answer puts the edits into the text of an implemented task.
#[test]
fn the_edits_of_an_implemented_task_never_go_into_it() {
    let base = task_files("Refunds", "active", "# T\n\nA\n");
    let built = task_files("Refunds", "graduated", "# T\n\nA\n");
    let edited = task_files("Refunds", "active", "# T\n\nMine\n");
    let two = Two::shared(&borrowed(&base), &borrowed(&built), &borrowed(&edited));
    let conflict = two.desk().list().unwrap().conflicts.remove(0);
    assert_eq!(conflict.piece.kind, PieceKind::Edits);
    let (outcome, _) = two.desk().decide(vec![answer(&conflict, Use::Waiting, None)]).unwrap();
    assert_eq!(outcome.refused.len(), 1);
    assert_eq!(two.here(&base[1].0).as_deref(), Some("# T\n\nA\n"));
}

// CFR-FR-CNTL: a join can commit the decision before the background thread hears of it.
// The commit has the mark also then.
#[test]
fn the_commit_of_a_join_names_the_decision() {
    let two = Two::shared(
        &[(SETTINGS, "runs = 4\n")],
        &[(SETTINGS, "runs = 2\n")],
        &[(SETTINGS, "runs = 6\n")],
    );
    let conflict = two.desk().list().unwrap().conflicts.remove(0);
    two.desk().decide(vec![answer(&conflict, Use::Waiting, None)]).unwrap();
    let store = repo::open_store(&two.dir).unwrap();
    commit_shared(&store, &Shares::default()).unwrap();
    let message = || {
        let head = store.head().unwrap().peel_to_commit().unwrap();
        head.message().unwrap_or_default().to_string()
    };
    assert!(message().contains("Decided: "), "{}", message());
    write_in(&two.dir, SETTINGS, "runs = 7\n");
    commit_shared(&store, &Shares::default()).unwrap();
    assert!(!message().contains("Decided: "));
    // The author puts the file back before the commit: there is no decision to tell.
    two.desk().undo(&conflict.id).unwrap();
    let conflict = two.desk().list().unwrap().conflicts.remove(0);
    two.desk().decide(vec![answer(&conflict, Use::Waiting, None)]).unwrap();
    write_in(&two.dir, SETTINGS, "runs = 7\n");
    commit_shared(&store, &Shares::default()).unwrap();
    write_in(&two.dir, SETTINGS, "runs = 9\n");
    commit_shared(&store, &Shares::default()).unwrap();
    assert!(!message().contains("Decided: "), "{}", message());
}

// CFR-FR-HJGR: the remote changes the passage two times, and another part too. The held
// task has one row for the passage, with the newest text.
#[test]
fn a_passage_that_changes_again_has_one_row() {
    let text =
        |a: &str, b: &str| task_files("Refunds", "active", &format!("# T\n\n{b}\n\nM\n\n{a}\n"));
    let (base, theirs, mine) = (text("A", "B"), text("A1", "B"), text("Mine", "B"));
    let two = Two::new(&borrowed(&base), &borrowed(&theirs), &borrowed(&mine));
    let store = repo::open_store(&two.dir).unwrap();
    commit_shared(&store, &Shares::default()).unwrap();
    two.push();
    let again = text("A2", "B, and more\nlines");
    colleague_does(&two.bare, &two.world.dir.path().join("again"), |clone| {
        put(clone, &borrowed(&again));
    });
    write_in(&two.dir, ".synthesis/notes/n1.toml", "body = \"x\"\n");
    commit_shared(&store, &Shares::default()).unwrap();
    two.push();
    assert_eq!(two.values(), [(Some(json!("Mine\n")), Some(json!("A2\n")))]);
}

/// A plan with the feature `f` and what stands below it.
fn tree_plan(items: &[(&str, &str, Option<&str>)], links: &[(&str, &str)]) -> String {
    let item = |(id, name, parent): &(&str, &str, Option<&str>)| {
        let kind = if id.starts_with('f') { "feature" } else { "task" };
        let mut item = json!({ "id": id, "kind": kind, "name": name });
        if let Some(parent) = parent {
            item["parentId"] = json!(parent);
        }
        item
    };
    let link = |(from, to): &(&str, &str)| json!({ "id": format!("{from}-{to}"), "from": from, "to": to, "type": "blocks" });
    json!({
        "version": 3,
        "items": items.iter().map(item).collect::<Vec<_>>(),
        "edges": links.iter().map(link).collect::<Vec<_>>(),
    })
    .to_string()
}

fn names_of(text: &str) -> Vec<String> {
    let plan: Value = serde_json::from_str(text).unwrap();
    let all = |list: &str, key: &str| -> Vec<String> {
        let list = plan[list].as_array().unwrap();
        list.iter().map(|entry| entry[key].as_str().unwrap().to_string()).collect()
    };
    let mut names = [all("items", "name"), all("edges", "id")].concat();
    names.sort();
    names
}

// CFR-FR-HESI, CFR-FR-REXU: this person deleted a feature with its tasks, and the colleague
// renamed one of the tasks. All of the feature stays until the answer.
#[test]
fn a_change_below_a_deleted_item_keeps_all_of_it() {
    let of = |name: &str| {
        let all = [
            ("f0", "Other", None),
            ("f", "F", None),
            ("t1", name, Some("f")),
            ("t2", "T2", Some("f")),
            ("t3", "T3", Some("f")),
        ];
        tree_plan(&all, &[("t1", "t2"), ("t2", "f0")])
    };
    let mine = tree_plan(&[("f0", "Other", None)], &[]);
    let two = Two::shared(&[(PLAN, &of("T1"))], &[(PLAN, &of("New"))], &[(PLAN, &mine)]);
    let all = ["F", "New", "Other", "T2", "T3", "t1-t2", "t2-f0"];
    assert_eq!(names_of(&two.there(PLAN).unwrap()), all);
    let list = two.desk().list().unwrap().conflicts;
    let feature = list.iter().find(|c| c.piece.key[1] == "f").unwrap();
    two.send(two.desk().decide(vec![answer(feature, Use::Waiting, None)]).unwrap().1);
    assert_eq!(names_of(&two.there(PLAN).unwrap()), ["Other"]);
    assert_eq!(two.desk().list().unwrap().conflicts.iter().filter(|c| c.is_open()).count(), 0);
    two.send(two.desk().undo(&feature.id).unwrap().1);
    assert_eq!(names_of(&two.there(PLAN).unwrap()), all);
}

// CFR-FR-HESI, CFR-FR-YCUT: the colleague deleted the feature with its tasks, and this
// person renamed a task of it, or added one. The task comes back with what stood above it.
#[test]
fn a_task_of_a_deleted_feature_comes_back_with_the_feature() {
    let base = tree_plan(&[("f0", "Other", None), ("f", "F", None), ("t1", "T1", Some("f"))], &[]);
    let theirs = tree_plan(&[("f0", "Other", None)], &[]);
    let renamed =
        tree_plan(&[("f0", "Other", None), ("f", "F", None), ("t1", "Mine", Some("f"))], &[]);
    let added = tree_plan(
        &[
            ("f0", "Other", None),
            ("f", "F", None),
            ("t1", "T1", Some("f")),
            ("t2", "Mine", Some("f")),
        ],
        &[],
    );
    for mine in [renamed, added] {
        let two = Two::shared(&[(PLAN, &base)], &[(PLAN, &theirs)], &[(PLAN, &mine)]);
        assert_eq!(names_of(&two.there(PLAN).unwrap()), ["Other"]);
        let list = two.desk().list().unwrap().conflicts;
        let task =
            list.iter().find(|c| c.waiting.value.as_ref().is_some_and(|v| v["name"] == "Mine"));
        let task = task.unwrap();
        let (outcome, written) = two.desk().decide(vec![answer(task, Use::Waiting, None)]).unwrap();
        assert_eq!((outcome.refused.len(), outcome.renewed.len()), (0, 0));
        two.send(written);
        assert_eq!(names_of(&two.there(PLAN).unwrap()), ["F", "Mine", "Other"]);
        two.send(two.desk().undo(&task.id).unwrap().1);
        assert_eq!(names_of(&two.there(PLAN).unwrap()), ["Other"]);
    }
}

// CFR-FR-SEBT: an answer that was refused shares nothing, also not later.
#[test]
fn a_refused_answer_shares_no_later_edit() {
    let base = task_files("Refunds", "active", "# T\n\nA\n");
    let theirs = task_files("Partial refunds", "active", "# T\n\nA\n");
    let mine = task_files("Refunds in parts", "active", "# T\n\nA\n");
    let two = Two::shared(&borrowed(&base), &borrowed(&theirs), &borrowed(&mine));
    let conflict = two.desk().list().unwrap().conflicts.remove(0);
    let long = "x".repeat(400);
    let (outcome, _) = two.desk().decide(vec![answer(&conflict, Use::Text, Some(&long))]).unwrap();
    assert_eq!(outcome.refused.len(), 1);
    write_in(&two.dir, &base[1].0, "# T\n\nNot ready\n");
    let conflict = two.desk().list().unwrap().conflicts.remove(0);
    assert!(conflict.held);
    two.send(two.desk().decide(vec![answer(&conflict, Use::Waiting, None)]).unwrap().1);
    assert_eq!(two.there(&base[1].0).as_deref(), Some("# T\n\nA\n"));
}

// CFR-FR-IERM: a task that the colleague moved after the conflict comes back where it was.
#[test]
fn a_moved_task_comes_back_in_its_new_folder() {
    let base = task_files("Refunds", "active", "# T\n\nA\n");
    let second = task_files("Refunds", "active", "# T\n\nA2\n");
    let gone: Vec<(&str, &str)> = base.iter().map(|(path, _)| (path.as_str(), "")).collect();
    let two = Two::shared(&borrowed(&base), &borrowed(&second), &gone);
    two.desk().list().unwrap();
    colleague_does(&two.bare, &two.world.dir.path().join("again"), |clone| {
        std::fs::create_dir_all(clone.join(".synthesis/drafts/Pay")).unwrap();
        std::fs::rename(clone.join(TASK), clone.join(TASK.replace("Core", "Pay"))).unwrap();
    });
    two.share();
    let conflict = two.desk().list().unwrap().conflicts.remove(0);
    two.send(two.desk().decide(vec![answer(&conflict, Use::Waiting, None)]).unwrap().1);
    let new = base[1].0.replace("Core", "Pay");
    assert_eq!((two.there(&base[1].0), two.there(&new)), (None, None));
    two.send(two.desk().undo(&conflict.id).unwrap().1);
    assert_eq!((two.there(&base[1].0), two.there(&new).as_deref()), (None, Some("# T\n\nA2\n")));
}

// DRS-FR-VWNK, CFR-FR-GNVQ: a join wrote the task while its tab was open. The save from the
// tab keeps the change of the colleague. Where both changed one passage, the text of the
// author stays, and the other one waits.
#[test]
fn a_save_from_an_open_tab_keeps_what_the_join_wrote() {
    let text = |a: &str, b: &str| format!("# T\n\n{a}\n\nM\n\n{b}\n");
    let task = |text: &str| task_files("Refunds", "active", text);
    let (base, theirs) = (task(&text("A", "B")), task(&text("A", "B1")));
    let mine = text("Mine", "B");
    let two = Two::new(&borrowed(&base), &borrowed(&theirs), &borrowed(&task(&mine)));
    commit_shared(&repo::open_store(&two.dir).unwrap(), &Shares::default()).unwrap();
    two.push();
    let there = two.here(&base[1].0).unwrap();
    assert_eq!(there, text("Mine", "B1"));
    let desk = two.desk();
    let more = text("Mine, and more", "B");
    let saved = super::super::saved::join_task(&desk, ID, &mine, &more, &there);
    assert_eq!((saved.text, saved.conflicts), (text("Mine, and more", "B1"), 0));

    let same = text("Mine", "B2");
    let saved = super::super::saved::join_task(&desk, ID, &mine, &same, &there);
    assert_eq!((saved.text.as_str(), saved.conflicts), (same.as_str(), 1));
    write_in(&two.dir, &base[1].0, &saved.text);
    assert_eq!(two.values(), [(Some(json!("B2\n")), Some(json!("B1\n")))]);
    let conflict = two.desk().list().unwrap().conflicts.remove(0);
    assert_eq!((conflict.shared, conflict.waiting.by.as_str()), (false, "Colleague"));

    // A newer commit of this person about another part of the task changes nothing in it.
    let two = Two::new(&borrowed(&base), &borrowed(&theirs), &[]);
    two.share();
    let renamed = task_files("Refunds in parts", "active", &text("A", "B1"));
    put(&two.dir, &borrowed(&renamed));
    let mut all = Shares::default();
    all.add_all();
    commit_shared(&repo::open_store(&two.dir).unwrap(), &all).unwrap();
    let (old, there) = (text("A", "B"), text("A", "B1"));
    let desk = two.desk();
    let saved = super::super::saved::join_task(&desk, ID, &old, &text("A", "B2"), &there);
    assert_eq!((saved.text, saved.conflicts), (text("A", "B2"), 1));
    // The name of the file and the folder can change while the text of the colleague comes.
    let moved = |path: &str| path.replace("/Core/", "/Pay/").replace("Refunds.md", "Parts.md");
    std::fs::create_dir_all(two.dir.join(".synthesis/drafts/Pay")).unwrap();
    std::fs::rename(two.dir.join(TASK), two.dir.join(moved(TASK))).unwrap();
    std::fs::rename(
        two.dir.join(base[1].0.replace("/Core/", "/Pay/")),
        two.dir.join(moved(&base[1].0)),
    )
    .unwrap();
    write_in(&two.dir, &moved(&base[0].0), &record("Parts", "active"));
    commit_shared(&repo::open_store(&two.dir).unwrap(), &all).unwrap();
    for (old, body, there) in [
        (old.clone(), text("A", "B2"), there.clone()),
        // A line of this person that is not shared stands in the same passage.
        ("# T\n\nMine\nB\n".into(), "# T\n\nMine 2\nB2\n".into(), "# T\n\nMine 1\nB1\n".into()),
    ] {
        let saved = super::super::saved::join_task(&two.desk(), ID, &old, &body, &there);
        assert_eq!((saved.text, saved.conflicts), (body, 1));
    }
    std::fs::remove_dir_all(two.dir.join(moved(TASK))).unwrap();
    put(&two.dir, &borrowed(&renamed));
    commit_shared(&repo::open_store(&two.dir).unwrap(), &all).unwrap();
    // A passage of this person, and one that is in no commit, gives way to the newer text.
    for own in ["B1 and mine", "B3"] {
        let own = text("A", own);
        put(&two.dir, &borrowed(&task(&own)));
        if own.contains("B3") {
            commit_shared(&repo::open_store(&two.dir).unwrap(), &all).unwrap();
        }
        let saved = super::super::saved::join_task(&desk, ID, &there, &text("A", "B4"), &own);
        assert_eq!((saved.text, saved.conflicts), (text("A", "B4"), 0));
    }
}

// CFR-FR-SEBT: an answer is in a commit before it returns. What the author types after it
// stays here.
#[test]
fn an_edit_after_an_answer_is_not_shared_with_it() {
    let base = task_files("Refunds", "active", "# T\n\nA\n");
    let theirs = task_files("Partial refunds", "active", "# T\n\nA\n");
    let mine = task_files("Refunds in parts", "active", "# T\n\nA\n");
    let two = Two::shared(&borrowed(&base), &borrowed(&theirs), &borrowed(&mine));
    let conflict = two.desk().list().unwrap().conflicts.remove(0);
    let (_, written) = two.desk().decide(vec![answer(&conflict, Use::Waiting, None)]).unwrap();
    let text = format!("{TASK}/files/Refunds in parts.md");
    let text = if two.here(&text).is_some() { text } else { base[1].0.clone() };
    write_in(&two.dir, &text, "# T\n\nNot ready\n");
    // The background thread gets the message of the answer after the edit.
    two.send(written);
    assert!(two.there(&base[0].0).unwrap().contains("Refunds in parts"));
    assert_eq!(two.there(&text).as_deref(), Some("# T\n\nA\n"));
}
