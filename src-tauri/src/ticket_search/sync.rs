//! The rules of one ticket update (TIX-FR-ANBL, TIX-FR-ALSW through
//! TIX-FR-FTMF).
//!
//! An update takes its source, its store, and the time, so that each rule is
//! tested with no network and no clock.

use super::github::{
    Body, Budget, Listed, Listing, Page, Repository, SourceError, TicketSource, ERR_REQUEST_FAILED,
    ERR_UNREACHABLE,
};
use super::store::{meta, Store, StoredTicket};

/// TIX-FR-UOPK: how old the last full pass is when the next one starts.
pub const FULL_PASS_EVERY: i64 = 12 * 3600;

/// TIX-FR-GGWV: the code that an update records when GitHub limits the rate.
pub const ERR_RATE_LIMITED: &str = crate::github_gate::ERR_RATE_LIMITED;

/// Why an update stopped before its end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stop {
    /// The setting went off or the project closed (TIX-FR-PLXI).
    Cancelled,
    /// GitHub permits the next request at this time (TIX-FR-GGWV, TIX-FR-QCON).
    RateLimited(i64),
    Failed(String),
}

/// The store, while the update is still wanted.
pub trait TicketWriter {
    /// Run `work` on the store. It refuses with [`Stop::Cancelled`] after the
    /// update was stopped, and then `work` does not run.
    fn with<T>(&self, work: impl FnOnce(&mut Store) -> Result<T, String>) -> Result<T, Stop>;
}

/// TIX-FR-FTMF: record how an update ended. A rate limit waits at least
/// [`SHORTEST_WAIT`] seconds.
pub fn record<W: TicketWriter>(writer: &W, now: i64, ended: Result<(), Stop>) -> Result<(), Stop> {
    let ended = ended.map_err(|stop| match stop {
        Stop::RateLimited(until) => Stop::RateLimited(until.max(now + SHORTEST_WAIT)),
        other => other,
    });
    match &ended {
        Ok(()) => writer.with(|s| {
            s.set_meta(meta::LAST_SUCCESS, &now.to_string())?;
            s.remove_meta(meta::LAST_ERROR)?;
            s.remove_meta(meta::RESUME_AT)
        })?,
        Err(Stop::RateLimited(until)) => writer.with(|s| {
            s.set_meta(meta::LAST_ERROR, ERR_RATE_LIMITED)?;
            s.set_meta(meta::RESUME_AT, &until.to_string())
        })?,
        Err(Stop::Failed(code)) => writer.with(|s| s.set_meta(meta::LAST_ERROR, code))?,
        Err(Stop::Cancelled) => {}
    }
    ended
}

/// TIX-FR-ANBL: remove the tickets of a repository that `named` does not hold.
/// `named` has the repository of each configured remote. The result says if
/// tickets were removed.
pub fn forget_unnamed<W: TicketWriter>(writer: &W, named: &[String]) -> Result<bool, Stop> {
    writer.with(|s| {
        let gone = s.meta(meta::REPOSITORY)?.is_some_and(|stored| !named.contains(&stored));
        if gone {
            s.clear()?;
        }
        Ok(gone)
    })
}

/// The stop of a lookup of the token and the repository that failed. A rate
/// limit keeps the time that GitHub gave (TIX-FR-GGWV).
pub fn lookup_stop(code: String, now: i64) -> Stop {
    if !crate::github_gate::is_limited(&code) {
        return Stop::Failed(code);
    }
    let until = code.split_once(": ").and_then(|(_, time)| crate::github_apps::unix_seconds(time));
    Stop::RateLimited(until.unwrap_or(now))
}

/// The values of one update.
pub struct Update<'a, W: TicketWriter> {
    pub writer: &'a W,
    pub source: &'a dyn TicketSource,
    pub secret: &'a str,
    pub repository: &'a Repository,
    /// The time now, in seconds since the Unix epoch.
    pub now: i64,
    /// Called after each page that was stored, with [`Update::changed`].
    pub page_stored: &'a mut dyn FnMut(&mut bool),
    /// Set when a stored ticket was added, changed, or removed.
    pub changed: &'a mut bool,
}

/// The shortest wait after a rate limit, so that a clock that runs ahead of
/// GitHub does not repeat the update at once.
const SHORTEST_WAIT: i64 = 60;

impl<W: TicketWriter> Update<'_, W> {
    /// Run the update and record how it ended (TIX-FR-FTMF).
    pub fn run(mut self) -> Result<(), Stop> {
        let ended = self.sync();
        record(self.writer, self.now, ended)
    }

    fn sync(&mut self) -> Result<(), Stop> {
        let key = self.repository.key();
        let replaced = self.writer.with(|s| {
            let replaced = s.meta(meta::REPOSITORY)?.is_some_and(|stored| stored != key);
            if replaced {
                s.clear()?;
            }
            s.set_meta(meta::REPOSITORY, &key)?;
            Ok(replaced)
        })?;
        *self.changed |= replaced;
        let (resume_at, complete, pass_active, last_pass) = self.writer.with(|s| {
            Ok((
                s.number(meta::RESUME_AT)?,
                s.meta(meta::COMPLETE)?.is_some(),
                s.meta(meta::PASS_ACTIVE)?.is_some(),
                s.number(meta::LAST_PASS)?,
            ))
        })?;
        if let Some(until) = resume_at.filter(|until| *until > self.now) {
            return Err(Stop::RateLimited(until));
        }
        let pass_due =
            !complete || pass_active || last_pass.is_none_or(|at| self.now - at >= FULL_PASS_EVERY);
        // A complete index takes the changes first, so that a long or a
        // stopped full pass does not hold them back.
        if complete {
            let budget = self.changes()?;
            if pass_due {
                reserve(budget)?;
            }
        }
        if pass_due {
            self.full_pass()?;
        }
        Ok(())
    }

    /// TIX-FR-ALSW: the tickets that changed since the newest change held.
    fn changes(&mut self) -> Result<Option<Budget>, Stop> {
        let since = self.writer.with(|s| s.meta(meta::SINCE))?;
        let listing = Listing::Since(since.clone());
        let mut newest = since.unwrap_or_default();
        let mut cursor: Option<String> = None;
        loop {
            let page = self.list(&listing, cursor.as_deref())?;
            let budget = self.store_page(&page.tickets)?.or(page.budget);
            // GitHub writes each time in one format, so text order is time order.
            if let Some(last) = page.tickets.iter().map(|t| &t.updated_at).max() {
                if *last > newest {
                    newest.clone_from(last);
                    self.writer.with(|s| s.set_meta(meta::SINCE, &newest))?;
                }
            }
            (self.page_stored)(self.changed);
            match page.next {
                None => return Ok(budget),
                Some(next) => {
                    reserve(budget)?;
                    cursor = Some(next);
                }
            }
        }
    }

    /// TIX-FR-UOPK, TIX-FR-QZAT: list every ticket, then remove those that
    /// GitHub did not list.
    fn full_pass(&mut self) -> Result<(), Stop> {
        let (pass, mut cursor) = self.writer.with(|s| {
            let id = s.number(meta::PASS_ID)?.unwrap_or(0);
            if s.meta(meta::PASS_ACTIVE)?.is_some() {
                return Ok((id, s.meta(meta::PASS_CURSOR)?));
            }
            s.set_meta(meta::PASS_ID, &(id + 1).to_string())?;
            s.set_meta(meta::PASS_ACTIVE, "1")?;
            s.remove_meta(meta::PASS_CURSOR)?;
            s.remove_meta(meta::PASS_HIGH)?;
            Ok((id + 1, None))
        })?;
        let mut resumed = cursor.is_some();
        loop {
            let page = match self.list(&Listing::Full, cursor.as_deref()) {
                Ok(page) => page,
                Err(Stop::Failed(code)) if resumed && code == ERR_REQUEST_FAILED => {
                    // GitHub can refuse an old position. The next update then
                    // starts the pass again.
                    self.writer.with(|s| s.remove_meta(meta::PASS_ACTIVE))?;
                    return Err(Stop::Failed(code));
                }
                Err(stop) => return Err(stop),
            };
            resumed = false;
            if let Some(newest) = &page.newest_update {
                self.writer.with(|s| s.set_meta(meta::PASS_HIGH, newest))?;
            }
            let budget = self.store_page(&page.tickets)?.or(page.budget);
            (self.page_stored)(self.changed);
            let Some(next) = page.next else { break };
            self.writer.with(|s| s.set_meta(meta::PASS_CURSOR, &next))?;
            reserve(budget)?;
            cursor = Some(next);
        }
        let now = self.now;
        let removed = self.writer.with(|s| {
            let removed = s.purge_unseen(pass)?;
            s.set_meta(meta::COMPLETE, "1")?;
            if let Some(high) = s.meta(meta::PASS_HIGH)? {
                s.set_meta(meta::SINCE, &high)?;
            }
            s.set_meta(meta::LAST_PASS, &now.to_string())?;
            s.remove_meta(meta::PASS_ACTIVE)?;
            s.remove_meta(meta::PASS_CURSOR)?;
            s.remove_meta(meta::PASS_HIGH)?;
            Ok(removed)
        })?;
        *self.changed |= removed > 0;
        Ok(())
    }

    fn list(&self, listing: &Listing, cursor: Option<&str>) -> Result<Page, Stop> {
        // A stopped update sends no further request (TIX-FR-OSKX).
        self.writer.with(|_| Ok(()))?;
        self.source.list(self.secret, self.repository, listing, cursor).map_err(stop_of)
    }

    /// Store one page. TIX-FR-YWCB: the body is read only for a ticket that is
    /// new or whose body was edited.
    fn store_page(&mut self, listed: &[Listed]) -> Result<Option<Budget>, Stop> {
        let (pass, wanted) = self.writer.with(|s| {
            let mut wanted = Vec::new();
            for ticket in listed {
                if s.ticket(ticket.number)?.is_none_or(|held| held.edited_at != ticket.edited_at) {
                    wanted.push(ticket.id.clone());
                }
            }
            Ok((s.number(meta::PASS_ID)?.unwrap_or(0), wanted))
        })?;
        let (bodies, budget) =
            if wanted.is_empty() { (Vec::new(), None) } else { self.bodies(&wanted)? };
        let changed = self.writer.with(|s| {
            let mut changed = false;
            for ticket in listed {
                let held = s.ticket(ticket.number)?;
                let read = bodies.iter().find(|b| b.id == ticket.id);
                let (body, edited_at) = match (read, held) {
                    (Some(read), _) => (read.body.clone(), read.edited_at.clone()),
                    (None, Some(held)) => (held.body, held.edited_at),
                    // Gone between the two reads.
                    (None, None) => continue,
                };
                changed |= s.upsert(
                    &StoredTicket {
                        number: ticket.number,
                        title: ticket.title.clone(),
                        body,
                        state: ticket.state.clone(),
                        issue_type: ticket.issue_type.clone(),
                        url: ticket.url.clone(),
                        edited_at,
                    },
                    pass,
                )?;
            }
            Ok(changed)
        })?;
        *self.changed |= changed;
        Ok(budget)
    }

    /// The bodies of `ids`. A response over the size limit divides the request
    /// in two, so large bodies do not stop the update. The budget is that of
    /// the last request.
    fn bodies(&self, ids: &[String]) -> Result<(Vec<Body>, Option<Budget>), Stop> {
        // A stopped update sends no further request (TIX-FR-OSKX).
        self.writer.with(|_| Ok(()))?;
        match self.source.bodies(self.secret, ids) {
            Err(SourceError::TooLarge) if ids.len() > 1 => {
                let (first, rest) = ids.split_at(ids.len() / 2);
                let (mut bodies, _) = self.bodies(first)?;
                let (more, budget) = self.bodies(rest)?;
                bodies.extend(more);
                Ok((bodies, budget))
            }
            other => other.map_err(stop_of),
        }
    }
}

fn stop_of(error: SourceError) -> Stop {
    match error {
        SourceError::RateLimited(until) => Stop::RateLimited(until),
        SourceError::Failed(code) => Stop::Failed(code),
        SourceError::TooLarge => Stop::Failed(ERR_UNREACHABLE.to_string()),
    }
}

/// TIX-FR-QCON: stop while half of the points are left for the scan, the claim,
/// and the delivery plan.
fn reserve(budget: Option<Budget>) -> Result<(), Stop> {
    match budget.filter(|b| b.remaining < b.limit / 2) {
        Some(budget) => Err(Stop::RateLimited(budget.reset_at)),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests;
