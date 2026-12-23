//! The one gate that every request to the GitHub API goes through
//! (`GTC-git.md` GTC-FR-YESM to GTC-FR-HZXW, GTC-FR-GOZL).
//!
//! GitHub bans an integration that continues to send while it is limited. So
//! after a limit answer the gate holds the credential, and a held request is
//! not sent. The state is in memory, and it holds no credential.

use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use serde_json::Value;

use crate::http::{HttpError, Request, Response};
use crate::log_fields;
use crate::logging::{self, Domain, Unpublished, BUFFER};

/// GTC-FR-HZXW: GitHub limits the requests of the credential. On the wire it
/// can be followed by `: ` and the RFC 3339 end of the hold.
pub const ERR_RATE_LIMITED: &str = "github_rate_limited";

/// GTC-FR-ZYFG: the first hold where GitHub names no time.
pub const FIRST_HOLD: Duration = Duration::from_secs(60);
/// GTC-FR-ZYFG: the longest hold where GitHub names no time. A window of the
/// primary limit is one hour, so a reset is never further away either.
const LONGEST_HOLD: Duration = Duration::from_secs(3600);
/// GTC-FR-ZYFG: the longest wait of a `Retry-After` that is kept.
const LONGEST_NAMED: Duration = Duration::from_secs(24 * 3600);

/// GTC-FR-SQEX: what a limit answer says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limit {
    /// The wait that GitHub names, where it names one that is not past.
    pub named: Option<Duration>,
    /// GTC-FR-TPOZ: `x-ratelimit-remaining: 0` caused it.
    pub spent: bool,
}

/// The time until `x-ratelimit-reset`, where `x-ratelimit-remaining` is 0. A
/// reset that is past, as a clock that runs ahead makes it, names no time.
fn spent_window<'a>(
    header: &impl Fn(&str) -> Option<&'a str>,
    now: u64,
) -> Option<Option<Duration>> {
    (header("x-ratelimit-remaining").map(str::trim) == Some("0")).then(|| {
        let reset = header("x-ratelimit-reset")?.trim().parse::<u64>().ok()?;
        let wait = Duration::from_secs(reset.saturating_sub(now)).min(LONGEST_HOLD);
        (!wait.is_zero()).then_some(wait)
    })
}

/// Whether a GraphQL answer names a rate limit.
fn graphql_limited(body: &str) -> bool {
    body.contains("RATE_LIMITED")
        && serde_json::from_str::<Value>(body).is_ok_and(|value| names_graphql_limit(&value))
}

/// GTC-FR-SQEX: a GraphQL answer with an error of the type `RATE_LIMITED`. Pure.
pub fn names_graphql_limit(value: &Value) -> bool {
    let errors = value.get("errors").and_then(Value::as_array);
    errors.is_some_and(|all| {
        all.iter().any(|e| e.get("type").and_then(Value::as_str) == Some("RATE_LIMITED"))
    })
}

/// GTC-FR-SQEX: the limit that a 4xx answer names, if it is a limit answer.
/// `now` is the Unix time in seconds. Pure.
pub fn limit_of<'a>(
    status: u16,
    header: impl Fn(&str) -> Option<&'a str>,
    body: &str,
    now: u64,
) -> Option<Limit> {
    let after = header("retry-after");
    // A value that is no number of seconds, or 0, names no time.
    let named = after
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|seconds| *seconds > 0)
        .map(|seconds| Duration::from_secs(seconds).min(LONGEST_NAMED));
    let window = spent_window(&header, now);
    let secondary = || body.to_ascii_lowercase().contains("secondary rate limit");
    let limited =
        status == 429 || (status == 403 && (window.is_some() || after.is_some() || secondary()));
    limited.then(|| match after {
        Some(_) => Limit { named, spent: false },
        None => Limit { named: window.flatten(), spent: window.is_some() },
    })
}

/// GTC-FR-SQEX: the limit of a GraphQL answer that names `RATE_LIMITED`. Pure.
pub fn limit_of_graphql<'a>(header: impl Fn(&str) -> Option<&'a str>, now: u64) -> Limit {
    let window = spent_window(&header, now);
    Limit { named: window.flatten(), spent: window.is_some() }
}

/// GTC-FR-TPOZ: the requests that share one primary limit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lane {
    Rest,
    Search,
    Graphql,
}

impl Lane {
    fn of(path: &str) -> Self {
        if path.ends_with("/graphql") {
            Lane::Graphql
        } else if path.starts_with("/search/") || path.contains("/v3/search/") {
            Lane::Search
        } else {
            Lane::Rest
        }
    }
}

/// The API host with its port, and a mark of the credential.
type Key = (String, u64);

/// The holds of one credential, as Unix times in milliseconds.
#[derive(Clone, Copy, Debug, Default)]
struct Holds {
    all: u64,
    lanes: [u64; 3],
    /// The limit answers in a row that named no time.
    unnamed: u32,
}

/// One hold that starts now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Started {
    until: u64,
    /// The wait until then. It is exact, so a caller can compare it with a limit.
    wait: Duration,
    spent: bool,
}

#[derive(Default)]
struct Gate {
    holds: Mutex<HashMap<Key, Holds>>,
}

impl Gate {
    fn with<T>(&self, key: &Key, act: impl FnOnce(&mut Holds) -> T) -> T {
        let mut holds = self.holds.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        act(holds.entry(key.clone()).or_default())
    }

    /// GTC-FR-HZXW: the end of the hold that stops a request of `lane`.
    fn held(&self, key: &Key, lane: Lane, now: u64) -> Option<u64> {
        let mut holds = self.holds.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        // An installation token lives for one hour, so old marks pile up.
        holds.retain(|_, h| {
            h.all.max(h.lanes.iter().copied().max().unwrap_or(0)) + LONGEST_HOLD.as_millis() as u64
                > now
        });
        let held = holds.get(key)?;
        let until = held.all.max(held.lanes[lane as usize]);
        (until > now).then_some(until)
    }

    /// GTC-FR-ZYFG: start the hold of a limit answer.
    fn limited(&self, key: &Key, lane: Lane, limit: Limit, now: u64) -> Started {
        self.with(key, |holds| {
            let held = if limit.spent { holds.lanes[lane as usize] } else { holds.all };
            let wait = match limit.named {
                Some(named) => named,
                // The answer to a request that was on its way when the hold
                // started is no further answer.
                None if held > now => Duration::ZERO,
                None => {
                    let doubled = FIRST_HOLD.saturating_mul(1 << holds.unnamed.min(10));
                    holds.unnamed += 1;
                    doubled.min(LONGEST_HOLD)
                }
            };
            let until = held.max(now + wait.as_millis() as u64);
            if limit.spent {
                holds.lanes[lane as usize] = until;
            } else {
                holds.all = until;
            }
            Started { until, wait: Duration::from_millis(until - now), spent: limit.spent }
        })
    }

    /// GTC-FR-ZYFG, GTC-FR-MIGL: a successful answer ends the count, and one
    /// that spent the window holds until the reset.
    fn succeeded(
        &self,
        key: &Key,
        lane: Lane,
        window: Option<Duration>,
        now: u64,
    ) -> Option<Started> {
        let mut holds = self.holds.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if window.is_none() && !holds.contains_key(key) {
            return None;
        }
        let holds = holds.entry(key.clone()).or_default();
        holds.unnamed = 0;
        let wait = window?;
        let until = now + wait.as_millis() as u64;
        holds.lanes[lane as usize] = until;
        Some(Started { until, wait, spent: true })
    }
}

static GATE: LazyLock<Gate> = LazyLock::new(Gate::default);

/// GTC-FR-YESM: a value that names a credential in this process and cannot give
/// it back.
pub(crate) fn mark_of(credential: &[u8]) -> u64 {
    static SEED: LazyLock<RandomState> = LazyLock::new(RandomState::new);
    SEED.hash_one(credential)
}

/// The Unix time in milliseconds.
pub(crate) fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// The Unix second at which a hold is over.
fn seconds(until_ms: u64) -> u64 {
    until_ms.div_ceil(1000)
}

/// Send `request` to GitHub through the gate. The statuses come back as the
/// request asks for them, and a limit answer is [`HttpError::GithubLimited`].
pub(crate) fn send(request: Request) -> Result<Response, HttpError> {
    let mark = mark_of(request.authorization());
    send_marked(request, mark)
}

/// [`send`] for a credential that changes with each request, as the signed
/// token of a GitHub App does. `mark` names who sends.
pub(crate) fn send_marked(request: Request, mark: u64) -> Result<Response, HttpError> {
    let as_errors = request.gives_statuses_as_errors();
    match exchange_marked(request, mark)? {
        (_, Some(started)) => Err(HttpError::GithubLimited(seconds(started.until))),
        (response, None) if as_errors && response.status >= 400 => {
            Err(HttpError::Status(response.status))
        }
        (response, None) => Ok(response),
    }
}

/// Send `request` through the gate and give the answer with any status, for a
/// caller that types and resends a failure itself. A limit answer comes with the
/// wait until its hold ends.
pub(crate) fn exchange(request: Request) -> Result<(Response, Option<Duration>), HttpError> {
    let mark = mark_of(request.authorization());
    exchange_marked(request, mark)
        .map(|(response, started)| (response, started.map(|started| started.wait)))
}

fn exchange_marked(request: Request, mark: u64) -> Result<(Response, Option<Started>), HttpError> {
    let (host, path) = request.host_and_path().ok_or(HttpError::Transport)?;
    let (key, lane) = ((host, mark), Lane::of(&path));
    if let Some(until) = GATE.held(&key, lane, now_ms()) {
        logging::log_debug(
            &Unpublished,
            &BUFFER,
            &[Domain::Backend, Domain::Remote],
            "a github request was not sent during a hold",
            log_fields! { "host" => key.0 },
        );
        return Err(HttpError::GithubLimited(seconds(until)));
    }
    let response = request.statuses_as_responses().send()?;
    let started = learn(&GATE, &key, lane, &response, now_ms());
    let limited = matches!(started, Some((_, true)));
    if let Some((started, _)) = started {
        logging::log_warn(
            &Unpublished,
            &BUFFER,
            &[Domain::Backend, Domain::Remote],
            "github requests are held after a rate limit",
            log_fields! {
                "host" => key.0,
                "cause" => if started.spent { "limit_spent" } else { "limit_answer" },
                "status" => response.status,
                "until" => crate::notes::format_rfc3339_utc(seconds(started.until) as i64),
            },
        );
    }
    Ok((response, started.filter(|_| limited).map(|(started, _)| started)))
}

/// What one answer changes at the gate: the hold that it starts, and whether
/// the answer itself is a limit answer.
fn learn(
    gate: &Gate,
    key: &Key,
    lane: Lane,
    response: &Response,
    now: u64,
) -> Option<(Started, bool)> {
    let header = |name: &str| response.header(name);
    let window = spent_window(&header, now / 1000);
    let limit = if response.status >= 400 {
        limit_of(response.status, header, &String::from_utf8_lossy(&response.body), now / 1000)
    } else if lane == Lane::Graphql && graphql_limited(response.text().unwrap_or_default()) {
        Some(limit_of_graphql(header, now / 1000))
    } else {
        None
    };
    match limit {
        Some(limit) => Some((gate.limited(key, lane, limit, now), true)),
        None if response.status < 400 => {
            gate.succeeded(key, lane, window.flatten(), now).map(|started| (started, false))
        }
        None => None,
    }
}

// ---------------------------------------------------------------------------
// The error on the wire and in words
// ---------------------------------------------------------------------------

/// GTC-FR-HZXW: `github_rate_limited: <time>` for a hold that ends at the Unix
/// second `until`.
pub fn limited_wire(until: u64) -> String {
    format!("{ERR_RATE_LIMITED}: {}", crate::notes::format_rfc3339_utc(until as i64))
}

/// Whether `error` is the typed error of a limit, with or without its time.
pub fn is_limited(error: &str) -> bool {
    error
        .strip_prefix(ERR_RATE_LIMITED)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(':'))
}

/// GTC-FR-HZXW: the words of a limit error, or `None` for any other error.
pub fn limited_text(error: &str) -> Option<String> {
    if !is_limited(error) {
        return None;
    }
    let until = error
        .split_once(": ")
        .and_then(|(_, time)| crate::github_apps::unix_seconds(time))
        .and_then(|at| u64::try_from(at).ok());
    Some(limited_words(until.map(|at| at.saturating_sub(now_ms() / 1000))))
}

/// GTC-FR-HZXW: the words for a hold that ends in `wait` seconds.
pub fn limited_words(wait: Option<u64>) -> String {
    let when = match wait.map(|seconds| seconds.div_ceil(60).max(1)) {
        Some(1) => "in 1 minute".to_string(),
        Some(minutes) => format!("in {minutes} minutes"),
        None => "later".to_string(),
    };
    format!("GitHub limits the requests of this token. Try again {when}.")
}

#[cfg(test)]
#[path = "github_gate/tests.rs"]
mod tests;
