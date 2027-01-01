//! The vectors of the ticket index (`TIX-ticket-index.md`), over the
//! embeddings service of [`Harness`] and its fake model.

use super::*;
use crate::ticket_search::{Mounted, TicketSearch};

// TIX-FR-CFFC, TIX-FR-OZTH: each passage gets one vector while embeddings work,
// a later update embeds no passage again, and a search uses the vectors.
#[test]
fn ticket_passages_are_embedded_once_and_found_by_their_vectors() {
    let h = Harness::new();
    h.ready();
    let dir = tempfile::tempdir().unwrap();
    let tickets = TicketSearch::new(false);
    let mounted = Mounted { key: "p".into(), dir: crate::fs::RootFs::for_root(dir.path()) };
    tickets.mount(|| Some((mounted, true))).unwrap();
    h.app.manage(tickets.clone());
    tickets.seed(&[(1, "Dark theme", "The sidebar stays bright.")]);
    let before = h.log.embedded.load(Ordering::SeqCst);

    tickets.run_update(h.handle(), 0);
    assert_eq!(h.log.embedded.load(Ordering::SeqCst), before + 1);
    tickets.seed(&[(1, "Dark theme", "The sidebar stays bright.")]);
    tickets.run_update(h.handle(), 60);
    assert_eq!(h.log.embedded.load(Ordering::SeqCst), before + 1);

    let found = crate::ticket_search::search(h.handle(), "zzzz", 5).unwrap().unwrap();
    assert_eq!(found.hits.iter().map(|hit| hit.number).collect::<Vec<_>>(), [1]);
}

// TIX-FR-FUGB: an update that is wanted during an embedding batch runs before
// the batches that are left, and each passage still gets its vector.
#[test]
fn an_update_runs_between_two_embedding_batches() {
    let h = Harness::new();
    h.ready();
    // With no open project the update fails at once, which shows that it ran.
    h.app.manage(crate::github_polling::TestSecret("secret".into()));
    let dir = tempfile::tempdir().unwrap();
    let tickets = TicketSearch::new(false);
    let mounted = Mounted { key: "p".into(), dir: crate::fs::RootFs::for_root(dir.path()) };
    tickets.mount(|| Some((mounted, true))).unwrap();
    h.app.manage(tickets.clone());
    tickets.run_update(h.handle(), 0);
    let titles: Vec<String> = (1..=40).map(|number| format!("Ticket {number}")).collect();
    let seeded: Vec<(u64, &str, &str)> =
        titles.iter().zip(1..).map(|(title, number)| (number, title.as_str(), "Text.")).collect();
    tickets.seed(&seeded);
    let before = h.embedded();
    let asked = tickets.clone();
    h.during_next_embed(move || asked.request_update());

    tickets.run_update(h.handle(), 60);

    assert_eq!(h.embedded(), before + 16, "the job stops after its batch");
    tickets.read_current(|s| s.remove_meta("last_error")).unwrap();
    let seen = Arc::new(std::sync::Mutex::new(None));
    let (reader, held) = (tickets.clone(), seen.clone());
    h.during_next_embed(move || {
        *held.lock().unwrap() = reader.read_current(|s| s.meta("last_error")).unwrap().flatten();
    });

    tickets.run_update(h.handle(), 120);

    assert_eq!(seen.lock().unwrap().as_deref(), Some("no_project_open"));
    assert_eq!(h.embedded(), before + 40);
}
