//! The laptops of a service: which ones are connected, what their windows show,
//! and what they missed (RNC-FR-HMQE, RNC-FR-ERJA, RNC-FR-NDIK, RNC-FR-TAKE).
//!
//! A **caller** is one running application of a laptop. It stays while its
//! connections come and go.

use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, MutexGuard};

use super::answers::{Answer, Answers, Asked};
use crate::environment::events::{NOTIFICATION, OPEN_URL};
use crate::environment::kept::{self, Body, Kept};
use crate::environment::protocol::{
    Back, ComesBack, Known, Laptop, Message, Outbox, Packing, Parcel, Partials, MOST_KNOWN,
};

/// How long the events of a lost laptop are kept, and how many bytes of them.
const KEEP_MS: u64 = 2 * 60_000;
const MOST_EVENTS: usize = 4 * 1024 * 1024;
/// How long the parts of a request are kept, and how many bytes for each caller.
const PARTS_MS: u64 = 10 * 60_000;
const MOST_PARTS: usize = 64 * 1024 * 1024;
/// A laptop that is away for longer gets full answers again.
const BODIES_MS: u64 = 60 * 60_000;
/// An application that is away for longer does not come back. RNC-FR-ONCE: a laptop
/// can sleep for days.
const GONE_MS: u64 = 7 * 24 * 60 * 60_000;

/// One connection.
pub struct Session {
    pub laptop: Laptop,
    pub outbox: Outbox,
    /// RNC-FR-BLDI: the two builds are the same.
    pub fits: bool,
    pub direct: bool,
    /// What did not arrive whole.
    pub partials: Partials,
    caller: String,
    attempt: u64,
}

struct Event {
    number: u64,
    message: Message,
    body: Vec<u8>,
}

struct Part {
    message: Message,
    body: Vec<u8>,
    at_ms: u64,
}

#[derive(Default)]
struct Caller {
    laptop: String,
    /// The start of the ids of its requests.
    prefix: String,
    /// The windows of the laptop, each with the project that it shows.
    windows: HashMap<String, Option<String>>,
    /// The events that the laptop did not say it heard.
    events: VecDeque<Event>,
    event_bytes: usize,
    last: u64,
    /// The events up to this one are gone.
    gone_to: u64,
    /// The laptop must read its state again, whatever it heard.
    broken: bool,
    /// Since when there is no connection.
    left_ms: Option<u64>,
    parts: HashMap<String, Part>,
    bodies: Kept,
}

/// The windows whose channels ended.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Left {
    pub laptop: String,
    pub windows: Vec<String>,
}

pub struct Joined {
    pub session: u64,
    pub continued: bool,
}

#[derive(Default)]
pub struct Sessions {
    live: HashMap<u64, Session>,
    callers: HashMap<String, Caller>,
    answers: Answers,
    next: u64,
}

/// What a request can build on.
enum Look {
    /// It ran or runs, or its connection is over.
    Nothing,
    New(Option<Body>),
}

impl Caller {
    fn shows(&self, project: &str) -> bool {
        self.windows.values().flatten().any(|shown| shown == project)
    }

    fn drop_events_to(&mut self, number: u64) {
        while self.events.front().is_some_and(|event| event.number <= number) {
            self.drop_event();
        }
    }

    fn drop_event(&mut self) {
        if let Some(event) = self.events.pop_front() {
            self.event_bytes -= event.body.len();
            self.gone_to = event.number;
        }
    }

    /// Keep the parts of the requests that a connection lost.
    fn keep_parts(&mut self, parcels: Vec<Parcel>, now: u64) {
        for (message, body) in parcels {
            match message {
                Message::Request { ref id, .. } if !body.is_empty() => {
                    let id = id.clone();
                    self.parts.insert(id, Part { message, body, at_ms: now });
                }
                Message::Rest { id, from } => {
                    if let Some(part) = self.parts.get_mut(&id) {
                        if part.body.len() as u64 == from {
                            part.body.extend(body);
                            part.at_ms = now;
                        }
                    }
                }
                _ => {}
            }
        }
        while self.parts.values().map(|part| part.body.len()).sum::<usize>() > MOST_PARTS {
            let largest = self.parts.iter().max_by_key(|(_, part)| part.body.len());
            let Some(id) = largest.map(|(id, _)| id.clone()) else { return };
            self.parts.remove(&id);
        }
    }

    fn left(&self, laptop: &str) -> Left {
        Left { laptop: laptop.to_string(), windows: self.windows.keys().cloned().collect() }
    }
}

/// The name of a running application. `None` for one that asks one thing.
fn caller_name(laptop: &str, session: &str) -> Option<String> {
    (!session.is_empty()).then(|| format!("{laptop}/{session}"))
}

impl Session {
    pub fn new(laptop: Laptop, outbox: Outbox, partials: Partials) -> Self {
        Self {
            laptop,
            outbox,
            fits: true,
            direct: false,
            partials,
            caller: String::new(),
            attempt: 0,
        }
    }
}

impl Sessions {
    /// Forget what is too old.
    pub fn sweep(&mut self, now: u64) {
        self.callers.retain(|_, caller| {
            caller.parts.retain(|_, part| now.saturating_sub(part.at_ms) < PARTS_MS);
            let away = caller.left_ms.map_or(0, |left| now.saturating_sub(left));
            if away > KEEP_MS && !caller.events.is_empty() {
                caller.gone_to = caller.last;
                caller.events.clear();
                caller.event_bytes = 0;
            }
            if away > BODIES_MS {
                caller.bodies = Kept::default();
            }
            if away > GONE_MS {
                self.answers.forget(&caller.laptop, |id| id.starts_with(&caller.prefix));
            }
            away <= GONE_MS
        });
        let live = &self.live;
        self.answers.sweep(now, |laptop| live.values().any(|s| s.laptop.id == laptop));
    }

    /// RNC-FR-UFBV: end the earlier connection of the same application. Its channels
    /// must end before the next connection makes new ones.
    pub fn end_earlier(&mut self, laptop: &str, back: &ComesBack, now: u64) -> Option<Left> {
        let caller = caller_name(laptop, &back.session)?;
        let earlier = self.live.iter().find(|(_, s)| s.caller == caller).map(|(n, _)| *n)?;
        self.leave(earlier, now)
    }

    /// Whether the application has a connection already that it started later. Then it
    /// gave this one up.
    pub fn is_given_up(&self, laptop: &str, back: &ComesBack) -> bool {
        let caller = caller_name(laptop, &back.session);
        self.live.values().any(|s| Some(&s.caller) == caller.as_ref() && s.attempt > back.attempt)
    }

    /// A laptop connected. `welcome` makes the first message, and the events that
    /// the laptop missed follow it.
    pub fn join(
        &mut self,
        mut session: Session,
        comes_back: &ComesBack,
        now: u64,
        welcome: impl FnOnce(Back) -> Message,
    ) -> Joined {
        self.sweep(now);
        self.next += 1;
        let number = self.next;
        let laptop = session.laptop.id.clone();
        let prefix = format!("{}-", comes_back.session);
        session.caller = caller_name(&laptop, &comes_back.session)
            .unwrap_or_else(|| format!("{laptop}#{number}"));
        session.attempt = comes_back.attempt;
        // Two connections can come at the same time.
        self.end_earlier(&laptop, comes_back, now);
        let caller = self.callers.entry(session.caller.clone()).or_default();
        let away = caller.left_ms.take().map(|left| now.saturating_sub(left));
        let heard = comes_back.heard;
        let continued = session.fits
            && !caller.broken
            && away.is_some_and(|away| away <= KEEP_MS)
            && (caller.gone_to..=caller.last).contains(&heard);
        if !continued {
            let (parts, bodies) =
                (std::mem::take(&mut caller.parts), std::mem::take(&mut caller.bodies));
            let laptop = laptop.clone();
            *caller = Caller { laptop, prefix, parts, bodies, ..Default::default() };
        }
        let part = |(id, part): (&String, &Part)| Known {
            id: id.clone(),
            part: Some(part.body.len() as u64),
        };
        let mut known = Vec::new();
        if session.fits {
            known.extend(caller.parts.iter().map(part));
            let answers = self.answers.known(&laptop);
            known.extend(answers.into_iter().filter(|known| known.id.starts_with(&caller.prefix)));
            known.truncate(MOST_KNOWN);
        }
        session.outbox.send(welcome(Back { continued, known }), Vec::new());
        if session.fits {
            session.outbox.fits();
        }
        if continued {
            caller.drop_events_to(heard);
            for event in &caller.events {
                session.outbox.send(event.message.clone(), event.body.clone());
            }
        }
        self.live.insert(number, session);
        Joined { session: number, continued }
    }

    /// The connection is over. `None` where another one took its place before.
    pub fn leave(&mut self, session: u64, now: u64) -> Option<Left> {
        let session = self.live.remove(&session)?;
        session.outbox.close();
        self.answers.left(now, &session.laptop.id);
        let caller = self.callers.get_mut(&session.caller)?;
        caller.keep_parts(session.partials.take(), now);
        caller.left_ms = Some(now);
        let left = caller.left(&session.laptop.id);
        if session.caller.contains('#') {
            // It asked one thing, and it does not come back.
            self.callers.remove(&session.caller);
            self.answers.forget(&session.laptop.id, |id| !id.contains('-'));
        }
        Some(left)
    }

    pub fn is_live(&self, session: u64) -> bool {
        self.live.contains_key(&session)
    }

    pub fn is_empty(&self) -> bool {
        self.live.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Session> {
        self.live.values()
    }

    fn windows(&self, session: &Session) -> impl Iterator<Item = &String> {
        self.callers.get(&session.caller).into_iter().flat_map(|c| c.windows.values().flatten())
    }

    /// The sessions with a window that shows the project.
    pub fn showing<'a>(&'a self, project: &'a str) -> impl Iterator<Item = &'a Session> {
        self.live.values().filter(move |s| self.windows(s).any(|shown| shown == project))
    }

    fn caller(&mut self, session: u64) -> Option<&mut Caller> {
        let caller = &self.live.get(&session)?.caller;
        self.callers.get_mut(caller)
    }

    /// A window that asks for something gets the streams and events of it.
    pub fn know_window(&mut self, session: u64, window: &str) {
        if let Some(caller) = self.caller(session) {
            caller.windows.entry(window.to_string()).or_default();
        }
    }

    /// The window is closed, or shows no project now.
    pub fn hide(&mut self, session: u64, window: &str) -> bool {
        self.caller(session).is_some_and(|caller| caller.windows.remove(window).is_some())
    }

    /// RNC-FR-HMQE: the laptop has the events up to this one.
    pub fn heard(&mut self, session: u64, number: u64) {
        if let Some(caller) = self.caller(session) {
            caller.drop_events_to(number);
        }
    }

    /// RNC-FR-TAKE: `window` of the laptop shows the project from here on, and no
    /// window of another laptop does. The link can be another one than that of the
    /// request, because a project takes a while to open.
    pub fn show(&mut self, laptop: &str, window: &str, project: &str) {
        let own = self.live.iter().filter(|(_, s)| s.laptop.id == laptop);
        let has_window = |s: &Session| {
            self.callers.get(&s.caller).is_some_and(|caller| caller.windows.contains_key(window))
        };
        let Some((own, name)) = own
            .max_by_key(|(number, session)| (has_window(session), **number))
            .map(|(_, session)| (session.caller.clone(), session.laptop.name.clone()))
        else {
            return;
        };
        for (key, caller) in self.callers.iter_mut() {
            let mut lost = Vec::new();
            for (label, shown) in caller.windows.iter_mut() {
                let is_own = *key == own && label == window;
                if shown.as_deref() == Some(project) && !is_own {
                    *shown = None;
                    lost.push(label.clone());
                }
            }
            // A laptop that connected again shows its own window still.
            if lost.is_empty() || caller.laptop == laptop {
                continue;
            }
            if caller.left_ms.is_some() {
                // It hears of it when it comes back and asks for the project.
                caller.broken = true;
            }
            for session in self.live.values().filter(|session| session.caller == *key) {
                for window in &lost {
                    let taken = Message::Taken { window: window.clone(), by: name.clone() };
                    session.outbox.send(taken, Vec::new());
                }
            }
        }
        // A window that closed in the meantime shows nothing.
        let shown = self.callers.get_mut(&own).and_then(|own| own.windows.get_mut(window));
        if let Some(shown) = shown {
            *shown = Some(project.to_string());
        }
    }

    /// The project is closed.
    pub fn close_project(&mut self, project: &str) {
        for shown in self.callers.values_mut().flat_map(|caller| caller.windows.values_mut()) {
            if shown.as_deref() == Some(project) {
                *shown = None;
            }
        }
    }

    // ---- Events and streams --------------------------------------------------

    /// RNC-FR-EVTS.
    pub fn event(&mut self, name: &str, project: Option<&str>, payload: &str, now: u64) {
        // RNV-FR-NTFY: with no laptop, these two do not wait for one.
        let waits = !matches!(name, NOTIFICATION | OPEN_URL);
        for (key, caller) in self.callers.iter_mut() {
            let hears = match caller.left_ms {
                None => true,
                Some(left) => waits && now.saturating_sub(left) <= KEEP_MS,
            };
            if !hears || !project.is_none_or(|project| caller.shows(project)) {
                continue;
            }
            let session = self.live.values().find(|session| session.caller == *key);
            if session.is_some_and(|session| !session.fits) {
                continue;
            }
            caller.last += 1;
            let message = Message::Event {
                name: name.to_string(),
                project: project.map(str::to_string),
                number: caller.last,
            };
            let body = payload.as_bytes().to_vec();
            if let Some(session) = session {
                session.outbox.send(message.clone(), body.clone());
            }
            caller.event_bytes += body.len();
            caller.events.push_back(Event { number: caller.last, message, body });
            while caller.event_bytes > MOST_EVENTS {
                caller.drop_event();
            }
        }
    }

    /// The connections that take the streams of a window.
    fn taking<'a>(&'a self, laptop: &'a str, window: &'a str) -> impl Iterator<Item = &'a Session> {
        self.live.values().filter(move |session| {
            let caller = self.callers.get(&session.caller);
            session.laptop.id == laptop && caller.is_some_and(|c| c.windows.contains_key(window))
        })
    }

    pub fn is_taking(&self, laptop: &str, window: &str) -> bool {
        self.taking(laptop, window).next().is_some()
    }

    /// RNC-FR-STRM: one message of a channel. Says if a laptop took it.
    pub fn channel(
        &self,
        laptop: &str,
        window: &str,
        channel: u32,
        raw: bool,
        body: &[u8],
    ) -> bool {
        let mut took = false;
        for session in self.taking(laptop, window) {
            let message = Message::Channel { window: window.to_string(), channel, raw };
            took |= session.outbox.send(message, body.to_vec());
        }
        took
    }

    // ---- Requests ------------------------------------------------------------

    /// The connection of the application that sent a request, because an earlier
    /// one can hang.
    fn to_caller(&self, laptop: &str, id: &str, message: Message, body: Vec<u8>) {
        let own = |s: &&Session| {
            s.laptop.id == laptop
                && s.caller.split('/').next_back().is_some_and(|session| id.starts_with(session))
        };
        let newest = self.live.iter().filter(|(_, s)| s.laptop.id == laptop);
        let newest = newest.max_by_key(|(number, _)| **number).map(|(_, session)| session);
        if let Some(session) = self.live.values().find(own).or(newest) {
            session.outbox.send(message, body);
        }
    }

    /// RNC-FR-ONCE: a request that came before gets its answer from the byte
    /// `from` on.
    pub fn again(&mut self, laptop: &str, id: &str, from: u64) -> bool {
        if !self.answers.has(laptop, id) {
            return false;
        }
        let (Answer { ok, raw, base, body }, from) = match self.answers.ask(laptop, id) {
            Asked::Answered(answer) if from <= answer.body.len() as u64 => (answer, from),
            // What the laptop has is a part of another answer than this one.
            Asked::Answered(answer) | Asked::Dropped(answer) => (answer, 0),
            Asked::New | Asked::Running => return true,
        };
        let message = Message::Answer { id: id.to_string(), ok, raw, base, from };
        self.to_caller(laptop, id, message, body[from as usize..].to_vec());
        true
    }

    fn look(&mut self, session: u64, id: &str, window: &str, base: &Packing) -> Look {
        // Also for a request that runs already: this link is a new one.
        self.know_window(session, window);
        let Some(laptop) = self.live.get(&session).map(|session| session.laptop.id.clone()) else {
            return Look::Nothing;
        };
        if self.again(&laptop, id, 0) {
            return Look::Nothing;
        }
        let Some(caller) = self.caller(session) else { return Look::Nothing };
        caller.parts.remove(id);
        Look::New(base.as_deref().and_then(|digest| caller.bodies.get(digest)))
    }

    /// Whether the request is still one to run.
    fn run(&mut self, session: u64, id: &str, document: Option<(String, Body)>) -> bool {
        let Some(laptop) = self.live.get(&session).map(|session| session.laptop.id.clone()) else {
            return false;
        };
        if let (Some((digest, body)), Some(caller)) = (document, self.caller(session)) {
            caller.bodies.put(digest, body);
        }
        self.answers.ask(&laptop, id) == Asked::New
    }

    /// RNC-FR-ERJA: the rest of a request. Gives the whole request.
    pub fn rest(&mut self, session: u64, id: &str, from: u64, body: Vec<u8>) -> Option<Parcel> {
        let caller = self.caller(session)?;
        match caller.parts.remove(id) {
            Some(mut part) if part.body.len() as u64 == from => {
                part.body.extend(body);
                Some((part.message, part.body))
            }
            _ => {
                self.ask_whole(session, id);
                None
            }
        }
    }

    fn ask_whole(&self, session: u64, id: &str) {
        if let Some(session) = self.live.get(&session) {
            session.outbox.send(Message::Whole { id: id.to_string() }, Vec::new());
        }
    }

    /// The running application of a session that has the same build.
    pub fn caller_of(&self, session: u64) -> Option<String> {
        self.live.get(&session).filter(|s| s.fits).map(|session| session.caller.clone())
    }

    pub fn confirm(&mut self, laptop: &str, ids: &[String]) {
        for id in ids {
            self.answers.confirm(laptop, id);
        }
    }
}

fn lock(sessions: &Mutex<Sessions>) -> MutexGuard<'_, Sessions> {
    sessions.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A request arrived. Gives its body where it is new. `document` where the next one
/// can build on it (RNC-FR-PSWO). Each terminal waits for the lock of the sessions, so
/// no large body is worked on under it.
pub fn accept(
    sessions: &Mutex<Sessions>,
    session: u64,
    (id, window, base): (&str, &str, &Packing),
    body: Vec<u8>,
    document: bool,
) -> Option<Vec<u8>> {
    let Look::New(before) = lock(sessions).look(session, id, window, base) else { return None };
    let Ok(Some(body)) = kept::unpack(body, base, |_| before) else {
        lock(sessions).ask_whole(session, id);
        return None;
    };
    let document = document.then(|| (kept::digest(&body), Body::new(body.clone())));
    lock(sessions).run(session, id, document).then_some(body)
}

/// Who asked, and what it has.
pub struct Asker {
    pub laptop: String,
    /// `None` for a laptop with another build.
    pub caller: Option<String>,
    pub id: String,
    /// RNC-FR-NDIK: the digest of the answer that the laptop has.
    pub has: Option<String>,
}

/// A request is done.
pub fn finish(
    sessions: &Mutex<Sessions>,
    now: u64,
    asker: &Asker,
    (ok, raw, body): (bool, bool, Vec<u8>),
) {
    let Asker { laptop, caller, id, has } = asker;
    let body = Body::new(body);
    let caller = caller.as_deref().filter(|_| ok);
    let before = caller.zip(has.as_deref()).and_then(|(caller, digest)| {
        lock(sessions).callers.get_mut(caller).and_then(|caller| caller.bodies.get(digest))
    });
    let (base, packed) = match caller {
        Some(_) => kept::pack(&body, before.as_deref().map(Vec::as_slice)),
        None => (None, None),
    };
    let keeps = caller.map(|caller| (caller, kept::digest(&body)));
    let mut sessions = lock(sessions);
    if let Some((caller, digest)) = keeps {
        if let Some(caller) = sessions.callers.get_mut(caller) {
            caller.bodies.put(digest, body.clone());
        }
    }
    let body = packed.map_or(body, Body::new);
    sessions.answers.done(now, laptop, id, Answer { ok, raw, base, body });
    sessions.again(laptop, id, 0);
}

#[cfg(test)]
mod tests;
