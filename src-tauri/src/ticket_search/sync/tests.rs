use std::cell::{Cell, RefCell};

use super::*;
use crate::ticket_search::tests::FakeTickets;

/// A store in a temporary folder, which a test can stop.
struct DirWriter {
    dir: crate::fs::RootFs,
    stopped: Cell<bool>,
}

impl TicketWriter for DirWriter {
    fn with<T>(&self, work: impl FnOnce(&mut Store) -> Result<T, String>) -> Result<T, Stop> {
        if self.stopped.get() {
            return Err(Stop::Cancelled);
        }
        let mut store = Store::open(&self.dir).map_err(Stop::Failed)?;
        work(&mut store).map_err(Stop::Failed)
    }
}

struct Run {
    _dir: tempfile::TempDir,
    writer: DirWriter,
    source: FakeTickets,
    repository: RefCell<Repository>,
}

const NOW: i64 = 1_000_000;

impl Run {
    fn new(tickets: u64) -> Run {
        let dir = tempfile::tempdir().unwrap();
        let source = FakeTickets::default();
        for number in 1..=tickets {
            source.add(number, &format!("Ticket {number}"), &format!("Body {number}"));
        }
        Run {
            writer: DirWriter {
                dir: crate::fs::RootFs::for_root(dir.path()),
                stopped: Cell::new(false),
            },
            _dir: dir,
            source,
            repository: RefCell::new(Repository {
                host: "github.com".into(),
                owner: "acme".into(),
                name: "widgets".into(),
            }),
        }
    }

    fn at(&self, now: i64) -> (Result<(), Stop>, bool) {
        let mut changed = false;
        let repository = self.repository.borrow().clone();
        let ended = Update {
            writer: &self.writer,
            source: &self.source,
            secret: "secret",
            repository: &repository,
            now,
            page_stored: &mut |_| {},
            changed: &mut changed,
        }
        .run();
        (ended, changed)
    }

    fn titles(&self) -> Vec<(u64, String, String)> {
        let store = Store::open(&self.writer.dir).unwrap();
        store.tickets().unwrap().into_iter().map(|t| (t.number, t.title, t.body)).collect()
    }

    fn numbers(&self) -> Vec<u64> {
        self.titles().into_iter().map(|t| t.0).collect()
    }

    fn meta(&self, key: &str) -> Option<String> {
        Store::open(&self.writer.dir).unwrap().meta(key).unwrap()
    }
}

fn reply(code: &str) -> Option<SourceError> {
    Some(SourceError::Failed(code.into()))
}

// TIX-FR-ALSW, TIX-FR-YWCB, TIX-FR-ZVKQ: the first pass takes every ticket;
// after it only the changes are listed, and only a new or edited body is read.
#[test]
fn after_the_first_pass_only_changes_are_read() {
    let run = Run::new(3);
    *run.source.page_size.lock().unwrap() = 2;

    assert_eq!(run.at(NOW), (Ok(()), true));
    assert_eq!(run.source.listings(), ["full:0", "full:2"]);
    assert_eq!(run.source.bodies_read(), ["I1", "I2", "I3"]);
    assert_eq!(run.meta(meta::COMPLETE).as_deref(), Some("1"));
    assert_eq!(run.meta(meta::LAST_SUCCESS), Some(NOW.to_string()));

    assert_eq!(run.at(NOW + 60), (Ok(()), false), "nothing changed");
    assert_eq!(run.source.listings(), ["since:2026-01-01T00:03:00Z:0"]);

    run.source.change(1, |t| t.title = "Renamed".into());
    run.source.change(2, |t| {
        t.body = "Edited".into();
        t.edited = 99;
    });
    run.source.add(4, "Ticket 4", "Body 4");
    assert_eq!(run.at(NOW + 120), (Ok(()), true));
    assert_eq!(run.source.bodies_read(), ["I2", "I4"]);
    let titles = run.titles();
    assert_eq!(titles[0], (1, "Renamed".into(), "Body 1".into()));
    assert_eq!(titles[1], (2, "Ticket 2".into(), "Edited".into()));
    assert_eq!(titles[3], (4, "Ticket 4".into(), "Body 4".into()));
}

// TIX-FR-YWCB: a response over the size limit divides the request, so the
// update reads each body.
#[test]
fn a_too_large_response_of_bodies_is_read_in_parts() {
    let run = Run::new(5);
    *run.source.bodies_limit.lock().unwrap() = 2;

    assert_eq!(run.at(NOW).0, Ok(()));

    assert_eq!(run.source.bodies_read(), ["I1", "I2", "I3", "I4", "I5"]);
    assert_eq!(run.numbers(), [1, 2, 3, 4, 5]);
}

// TIX-FR-GGWV, TIX-FR-QZAT: a rate limit keeps what is stored, sends nothing
// before its time, and the pass then continues from its position.
#[test]
fn a_rate_limit_keeps_the_pass_and_continues_it() {
    let run = Run::new(4);
    *run.source.page_size.lock().unwrap() = 2;
    let until = NOW + 500;
    *run.source.failures.lock().unwrap() = vec![None, Some(SourceError::RateLimited(until))];

    assert_eq!(run.at(NOW).0, Err(Stop::RateLimited(until)));
    assert_eq!(run.numbers(), [1, 2]);
    assert_eq!(run.meta(meta::COMPLETE), None);
    assert_eq!(run.meta(meta::LAST_ERROR).as_deref(), Some(ERR_RATE_LIMITED));
    run.source.listings();

    assert_eq!(run.at(NOW + 10).0, Err(Stop::RateLimited(until)));
    assert!(run.source.listings().is_empty(), "no request before the time");

    assert_eq!(run.at(until).0, Ok(()));
    assert_eq!(run.source.listings(), ["full:2"]);
    assert_eq!(run.numbers(), [1, 2, 3, 4]);
    assert_eq!(run.meta(meta::LAST_ERROR), None);
}

// TIX-FR-QCON: half of the points stay for the other readers.
#[test]
fn an_update_stops_at_half_of_the_points() {
    let run = Run::new(4);
    *run.source.page_size.lock().unwrap() = 2;
    *run.source.budget.lock().unwrap() =
        Some(Budget { limit: 5000, remaining: 2499, reset_at: NOW + 900 });

    assert_eq!(run.at(NOW).0, Err(Stop::RateLimited(NOW + 900)));
    assert_eq!(run.numbers(), [1, 2]);
    // A reset time that is past on this clock still gives a wait.
    *run.source.budget.lock().unwrap() = Some(Budget { limit: 5000, remaining: 0, reset_at: 0 });
    *run.source.page_size.lock().unwrap() = 1;
    assert_eq!(run.at(NOW + 900).0, Err(Stop::RateLimited(NOW + 960)));
}

// TIX-FR-UOPK: a deleted ticket leaves with the next full pass, which starts
// 12 hours after the last one.
#[test]
fn a_deleted_ticket_leaves_with_the_next_full_pass() {
    let run = Run::new(3);
    run.at(NOW).0.unwrap();
    run.source.remove(2);

    run.at(NOW + FULL_PASS_EVERY - 1).0.unwrap();
    assert_eq!(run.numbers(), [1, 2, 3]);

    assert_eq!(run.at(NOW + FULL_PASS_EVERY), (Ok(()), true));
    assert_eq!(run.numbers(), [1, 3]);
}

// TIX-FR-FTMF, TIX-FR-QZAT: a failure keeps the index and names its code; a
// refused position starts the pass again.
#[test]
fn a_failure_keeps_the_index_and_a_refused_position_restarts_the_pass() {
    let run = Run::new(2);
    *run.source.page_size.lock().unwrap() = 1;
    *run.source.failures.lock().unwrap() = vec![None, reply("github_unreachable")];
    assert_eq!(run.at(NOW).0, Err(Stop::Failed("github_unreachable".into())));
    assert_eq!(run.numbers(), [1]);
    assert_eq!(run.meta(meta::LAST_ERROR).as_deref(), Some("github_unreachable"));
    run.source.listings();

    *run.source.failures.lock().unwrap() = vec![reply(ERR_REQUEST_FAILED)];
    assert!(run.at(NOW + 1).0.is_err());
    run.at(NOW + 2).0.unwrap();
    assert_eq!(run.source.listings(), ["full:1", "full:0", "full:1"]);
    assert_eq!(run.numbers(), [1, 2]);
}

// TIX-FR-ANBL: the tickets of another repository leave the index.
#[test]
fn another_repository_replaces_the_tickets() {
    let run = Run::new(2);
    run.at(NOW).0.unwrap();
    run.source.remove(1);
    run.repository.borrow_mut().name = "gadgets".into();
    run.source.listings();

    assert_eq!(run.at(NOW + 1), (Ok(()), true));

    assert_eq!(run.source.listings(), ["full:0"]);
    assert_eq!(run.numbers(), [2]);
}

// TIX-FR-UOPK, TIX-FR-QZAT: a full pass that stops removes nothing. When it
// continues, only the ticket that GitHub did not list leaves.
#[test]
fn a_full_pass_that_stops_removes_nothing_until_it_ends() {
    let run = Run::new(4);
    *run.source.page_size.lock().unwrap() = 2;
    run.at(NOW).0.unwrap();
    run.source.remove(3);

    // The list of changes, then the first page of the pass, then the fault.
    *run.source.failures.lock().unwrap() = vec![None, None, reply("github_unreachable")];
    assert!(run.at(NOW + FULL_PASS_EVERY).0.is_err());
    assert_eq!(run.numbers(), [1, 2, 3, 4]);

    run.source.change(1, |t| t.title = "Renamed".into());
    run.at(NOW + FULL_PASS_EVERY + 1).0.unwrap();
    assert_eq!(run.numbers(), [1, 2, 4]);
    assert_eq!(run.titles()[0].1, "Renamed");
}

// TIX-FR-GGWV, TIX-FR-YQRB: a limit while the repository is looked up keeps the
// time of GitHub and the typed code.
#[test]
fn a_limit_of_the_lookup_waits_for_the_time_of_github() {
    let until = crate::github_apps::unix_seconds("2026-01-01T00:00:00Z").unwrap();
    let wire = crate::github_gate::limited_wire(until as u64);

    assert_eq!(lookup_stop(wire, NOW), Stop::RateLimited(until));
    assert_eq!(lookup_stop(ERR_RATE_LIMITED.into(), NOW), Stop::RateLimited(NOW));
    let refused = "github_no_remote".to_string();
    assert_eq!(lookup_stop(refused.clone(), NOW), Stop::Failed(refused));
}
