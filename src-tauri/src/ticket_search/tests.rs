use std::sync::{Arc, Mutex};

use tauri::test::MockRuntime;
use tauri::Manager;

use super::*;
use crate::global_settings::GlobalSettingsStore;
use crate::github_polling::tests::Harness;

/// One issue of [`FakeTickets`].
#[derive(Clone)]
pub(crate) struct FakeTicket {
    pub number: u64,
    pub title: String,
    pub body: String,
    pub state: &'static str,
    /// The order of the last change.
    pub updated: u32,
    /// The order of the last edit of the body, 0 for none.
    pub edited: u32,
}

fn time(order: u32) -> String {
    format!("2026-01-01T{:02}:{:02}:00Z", order / 60, order % 60)
}

/// The issues of one repository, and what was asked of them.
#[derive(Default)]
pub(crate) struct FakeTickets {
    pub tickets: Mutex<Vec<FakeTicket>>,
    /// 0 reads as [`github::PAGE_SIZE`].
    pub page_size: Mutex<usize>,
    /// The answers of the next listings: `Some` fails one.
    pub failures: Mutex<Vec<Option<SourceError>>>,
    pub budget: Mutex<Option<Budget>>,
    /// Each listing as `full:<cursor>` or `since:<time>:<cursor>`.
    pub listings: Mutex<Vec<String>>,
    pub bodies_read: Mutex<Vec<String>>,
    clock: Mutex<u32>,
}

impl FakeTickets {
    fn tick(&self) -> u32 {
        let mut clock = self.clock.lock().unwrap();
        *clock += 1;
        *clock
    }

    pub fn add(&self, number: u64, title: &str, body: &str) {
        let updated = self.tick();
        self.tickets.lock().unwrap().push(FakeTicket {
            number,
            title: title.into(),
            body: body.into(),
            state: "open",
            updated,
            edited: 0,
        });
    }

    pub fn change(&self, number: u64, change: impl FnOnce(&mut FakeTicket)) {
        let updated = self.tick();
        let mut tickets = self.tickets.lock().unwrap();
        let ticket = tickets.iter_mut().find(|t| t.number == number).unwrap();
        change(ticket);
        ticket.updated = updated;
    }

    pub fn remove(&self, number: u64) {
        self.tickets.lock().unwrap().retain(|t| t.number != number);
    }

    pub fn listings(&self) -> Vec<String> {
        std::mem::take(&mut self.listings.lock().unwrap())
    }

    pub fn bodies_read(&self) -> Vec<String> {
        std::mem::take(&mut self.bodies_read.lock().unwrap())
    }
}

impl TicketSource for FakeTickets {
    fn list(
        &self,
        _secret: &str,
        repository: &Repository,
        listing: &Listing,
        cursor: Option<&str>,
    ) -> Result<Page, SourceError> {
        let at = cursor.unwrap_or("0");
        self.listings.lock().unwrap().push(match listing {
            Listing::Full => format!("full:{at}"),
            Listing::Since(since) => format!("since:{}:{at}", since.as_deref().unwrap_or("-")),
        });
        let failure = {
            let mut failures = self.failures.lock().unwrap();
            (!failures.is_empty()).then(|| failures.remove(0)).flatten()
        };
        if let Some(failure) = failure {
            return Err(failure);
        }
        let all = self.tickets.lock().unwrap().clone();
        let newest = all.iter().map(|t| t.updated).max().map(time);
        let mut matching: Vec<FakeTicket> = match listing {
            Listing::Full => all,
            Listing::Since(since) => {
                let mut changed: Vec<FakeTicket> = all
                    .into_iter()
                    .filter(|t| since.as_ref().is_none_or(|s| time(t.updated) >= *s))
                    .collect();
                changed.sort_by_key(|t| t.updated);
                changed
            }
        };
        let size = match *self.page_size.lock().unwrap() {
            0 => github::PAGE_SIZE,
            size => size,
        };
        let start: usize = at.parse().unwrap();
        let next = (matching.len() > start + size).then(|| (start + size).to_string());
        matching = matching.into_iter().skip(start).take(size).collect();
        Ok(Page {
            tickets: matching
                .into_iter()
                .map(|t| Listed {
                    id: format!("I{}", t.number),
                    number: t.number,
                    title: t.title,
                    state: t.state.into(),
                    issue_type: Some("Bug".into()),
                    url: format!(
                        "https://{}/{}/{}/issues/{}",
                        repository.host, repository.owner, repository.name, t.number
                    ),
                    updated_at: time(t.updated),
                    edited_at: if t.edited == 0 { String::new() } else { time(t.edited) },
                })
                .collect(),
            next,
            newest_update: newest.filter(|_| *listing == Listing::Full && cursor.is_none()),
            budget: *self.budget.lock().unwrap(),
        })
    }

    fn bodies(
        &self,
        _secret: &str,
        ids: &[String],
    ) -> Result<(Vec<Body>, Option<Budget>), SourceError> {
        self.bodies_read.lock().unwrap().extend(ids.iter().cloned());
        let tickets = self.tickets.lock().unwrap();
        let bodies = ids
            .iter()
            .filter_map(|id| {
                let t = tickets.iter().find(|t| format!("I{}", t.number) == *id)?;
                Some(Body {
                    id: id.clone(),
                    body: t.body.clone(),
                    edited_at: if t.edited == 0 { String::new() } else { time(t.edited) },
                })
            })
            .collect();
        Ok((bodies, *self.budget.lock().unwrap()))
    }
}

/// An open project with a GitHub remote, a ticket source that is a fake, and
/// ticket search with no thread.
pub(crate) struct Fixture {
    pub harness: Harness,
    pub source: Arc<FakeTickets>,
}

impl Fixture {
    /// The setting is off, as for each new project.
    pub fn new() -> Fixture {
        Fixture::over(Harness::new())
    }

    pub fn over(harness: Harness) -> Fixture {
        let source = Arc::new(FakeTickets::default());
        source.add(1, "Export fails for large files", "The export crashes above 2 GB.");
        source.add(2, "Dark theme", "The sidebar stays bright.");
        let app = &harness.app;
        app.manage(GlobalSettingsStore::with_path(harness.store.path().join("synthesis.toml")));
        app.manage(TicketSearch::new(false));
        app.manage(TicketSourceSeam(source.clone()));
        on_content_root_mounted(app.handle());
        Fixture { harness, source }
    }

    pub fn handle(&self) -> tauri::AppHandle<MockRuntime> {
        self.harness.handle()
    }

    pub fn service(&self) -> TicketSearch {
        self.handle().state::<TicketSearch>().inner().clone()
    }

    /// Run the update that is wanted, as the thread does.
    pub fn update(&self) {
        self.service().run_update(&self.handle(), service::unix_now());
    }

    /// Turn ticket search on and finish its first sync.
    pub fn enable(&self) -> TicketSearchState {
        commands::set_enabled(&self.handle(), true).unwrap();
        self.update();
        state(&self.handle()).unwrap()
    }

    pub fn numbers(&self, query: &str) -> Vec<u64> {
        let answer = search(&self.handle(), query, 5).unwrap().expect("ticket search is on");
        answer.hits.iter().map(|hit| hit.number).collect()
    }

    fn store_exists(&self) -> bool {
        self.harness.dir.path().join(store::STORE_FILE).exists()
    }
}

// TIX-FR-XPPW, TIX-FR-OSKX: off by default, so no request, no store, and no
// search, also when a scan asks for an update.
#[test]
fn a_project_has_no_ticket_search_until_the_author_turns_it_on() {
    let fixture = Fixture::new();
    request_update(&fixture.handle());
    fixture.update();

    assert_eq!(state(&fixture.handle()).unwrap(), TicketSearchState::default());
    assert_eq!(search(&fixture.handle(), "export", 5).unwrap(), None);
    assert!(!is_on(&fixture.handle()));
    assert!(fixture.source.listings().is_empty());
    assert!(!fixture.store_exists());
}

// TIX-FR-JXNF, TIX-FR-ORGM, TIX-FR-DXQJ, TIX-FR-KCRW, TIX-FR-OQNE,
// TIX-FR-PLXI, TIX-FR-ACGU: on indexes the tickets and finds them with no
// request to GitHub; off deletes the store.
#[test]
fn turning_it_on_indexes_the_tickets_and_off_deletes_them() {
    let fixture = Fixture::new();
    let on = fixture.enable();

    assert!(on.enabled && on.complete && !on.updating);
    assert_eq!((on.ticket_count, on.last_error), (2, None));
    assert!(on.last_success_at.is_some());
    fixture.source.listings();
    fixture.source.bodies_read();
    let found = search(&fixture.handle(), "export crashes on big documents", 5).unwrap().unwrap();
    assert_eq!(found.gap, None);
    assert_eq!(
        found.hits[0],
        TicketHit {
            number: 1,
            title: "Export fails for large files".into(),
            state: "open".into(),
            issue_type: Some("Bug".into()),
            url: "https://github.com/acme/widgets/issues/1".into(),
            passage: "The export crashes above 2 GB.".into(),
        }
    );

    assert!(fixture.source.listings().is_empty() && fixture.source.bodies_read().is_empty());

    let off = commands::set_enabled(&fixture.handle(), false).unwrap();
    assert_eq!(off, TicketSearchState::default());
    assert!(!fixture.store_exists());
    assert_eq!(search(&fixture.handle(), "export", 5).unwrap(), None);
}

// TIX-FR-PLXI: an update that was stopped writes nothing.
#[test]
fn an_update_that_the_author_stops_leaves_no_store() {
    let fixture = Fixture::new();
    commands::set_enabled(&fixture.handle(), true).unwrap();
    let stale = fixture.service();
    commands::set_enabled(&fixture.handle(), false).unwrap();

    stale.run_update(&fixture.handle(), 0);

    assert!(!fixture.store_exists());
}

// TIX-FR-FMIK: an open with the setting off deletes a store that is left.
#[test]
fn an_open_with_the_setting_off_deletes_a_store_that_is_left() {
    let fixture = Fixture::new();
    fixture.enable();
    on_project_closed(&fixture.handle());
    let handle = fixture.handle();
    let settings = handle.state::<GlobalSettingsStore>();
    let key = handle.state::<crate::project::ProjectState>().slot_key();
    settings.save_ticket_search(&key, false).unwrap();

    on_content_root_mounted(&handle);

    assert!(!fixture.store_exists());
}

// GPP-FR-ATQQ, TIX-FR-DZLE, TIX-FR-CYZI: a scan asks for an update and does
// not run it. A new title is found after the update.
#[test]
fn a_scan_asks_for_the_update_that_finds_a_new_title() {
    let fixture = Fixture::new();
    fixture.enable();
    fixture.source.listings();
    fixture.source.change(2, |t| t.title = "Printing loses the margins".into());

    // With no selected GitHub Project the poll itself refuses.
    let _ = crate::github_polling::poll_impl(&fixture.handle());
    assert!(fixture.source.listings().is_empty(), "the scan does not wait for the update");
    fixture.update();

    assert_eq!(fixture.numbers("printing margins"), vec![2]);
}

// TKS-FR-IGTZ, SCC-FR-WQTR: an index that is not complete says so.
#[test]
fn an_incomplete_index_reports_its_gap() {
    let fixture = Fixture::new();
    *fixture.source.failures.lock().unwrap() =
        vec![Some(SourceError::RateLimited(i64::from(u32::MAX)))];

    let on = fixture.enable();

    assert!(!on.complete);
    assert_eq!(on.last_error.unwrap().code, "github_rate_limited");
    let answer = search(&fixture.handle(), "export", 5).unwrap().unwrap();
    assert_eq!(
        answer.gap,
        Some(IndexGap { complete: false, failed: true, last_success_at: None })
    );
}

// TIX-FR-YQRB: a project with no GitHub remote records the refusal.
#[test]
fn an_update_without_a_repository_records_the_refusal() {
    let fixture = Fixture::new();
    let repo = git2::Repository::open(fixture.harness.dir.path()).unwrap();
    repo.remote_delete("origin").unwrap();

    let on = fixture.enable();

    assert!(on.last_error.is_some(), "{on:?}");
    assert!(fixture.source.listings().is_empty());
}

// TIX-FR-ZYEO: only a number that the index holds gives an address.
#[test]
fn only_an_indexed_ticket_has_an_address() {
    let fixture = Fixture::new();
    fixture.enable();

    assert_eq!(
        commands::indexed_address(&fixture.handle(), 1).unwrap(),
        "https://github.com/acme/widgets/issues/1"
    );
    assert_eq!(
        commands::indexed_address(&fixture.handle(), 99),
        Err(ERR_NOT_INDEXED.to_string())
    );
}

// TIX-FR-CFFC, TIX-FR-OZTH: with no embeddings the search is BM25 alone, and
// the store holds no vector.
#[test]
fn without_embeddings_the_index_holds_no_vector() {
    let fixture = Fixture::new();
    fixture.enable();

    let model = fixture.service().read_current(|s| s.meta(store::meta::VECTOR_MODEL)).unwrap();

    assert_eq!(model, Some(None));
    assert_eq!(fixture.numbers("sidebar"), vec![2]);
}
