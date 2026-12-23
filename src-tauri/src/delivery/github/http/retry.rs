//! GDP-FR-MHKY, GDP-FR-CJVB, GDP-FR-WMQK, GDP-FR-CZSY: the type of a failed
//! tracker request, and the resend of a request after a temporary failure.
//!
//! A batch of plan writes sends many requests in a short time, and GitHub
//! refuses some of them with a rate limit, or a 5xx, or the connection
//! breaks. Each such request goes again after a random wait. A request that
//! creates an issue goes again only after a rate limit, because GitHub did
//! not run it then. After any other failure GitHub can have made the issue,
//! and a second create makes a duplicate.

use std::time::Duration;

use serde_json::Value;

use crate::github_gate::{limit_of, limit_of_graphql, names_graphql_limit, Limit, FIRST_HOLD};
use crate::github_polling::records::{ERR_GITHUB_UNREACHABLE, ERR_REQUEST_FAILED};

use super::GithubTracker;

/// GDP-FR-MHKY: a limit answer of GitHub, or a request that the gate held.
pub use crate::github_gate::ERR_RATE_LIMITED;
/// GDP-FR-MHKY: a 500, 502, 503, or 504 answer.
pub const ERR_UNAVAILABLE: &str = "github_unavailable";
/// GDP-FR-WMQK: a create whose answer did not come, so GitHub can have made
/// the issue.
pub const ERR_OUTCOME_UNKNOWN: &str = "github_outcome_unknown";

/// GDP-FR-LQWE: how far back a lookup for an issue that an earlier create
/// made starts before that create, so a clock of this machine that runs ahead
/// of GitHub's does not hide the issue.
pub const CLOCK_MARGIN_SECS: i64 = 300;

/// GDP-FR-CJVB: the attempts of one request, the first one included.
pub const MAX_ATTEMPTS: u32 = 4;
/// GDP-FR-CJVB: the limit of the random wait before the first resend. Each
/// resend after it doubles the limit.
const FIRST_LIMIT: Duration = Duration::from_secs(1);
/// GDP-FR-CJVB: no random wait is longer than this.
const LIMIT_CEILING: Duration = Duration::from_secs(20);
/// GDP-FR-CJVB: a longer named wait stops the request, because a resend before
/// its end is a request while GitHub limits the token.
const NAMED_CEILING: Duration = Duration::from_secs(60);
/// GDP-FR-CJVB: the waits of one request add up to this at most. A request
/// whose next wait passes it stops with its error, so a decision does not hold
/// the edit queue for minutes.
pub const WAIT_BUDGET: Duration = Duration::from_secs(90);

/// One answer of GitHub, any status, with the headers that the type of a
/// failure reads.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Answer {
    pub status: u16,
    /// The headers by lower-case name.
    pub headers: Vec<(String, String)>,
    pub body: String,
    /// GTC-FR-ZYFG: the Unix second at which the hold of a limit answer ends,
    /// as the gate keeps it.
    pub held_until: Option<u64>,
}

impl Answer {
    /// A 200 answer with `body`.
    pub fn ok(body: String) -> Self {
        Answer { status: 200, body, ..Answer::default() }
    }

    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }

    /// GDP-FR-CJVB: the wait until the hold of this limit answer ends.
    fn wait_of(&self, limit: Limit, now: u64) -> Duration {
        match self.held_until {
            Some(until) => Duration::from_secs(until.saturating_sub(now).max(1)),
            // GTC-FR-ZYFG: a limit that names no time is held for one minute.
            None => limit.named.unwrap_or(FIRST_HOLD),
        }
    }
}

/// The headers that the type of a failure reads.
pub const READ_HEADERS: [&str; 3] = ["retry-after", "x-ratelimit-remaining", "x-ratelimit-reset"];

/// GDP-FR-MHKY: one failed attempt, typed. It carries no request text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
    pub code: String,
    pub status: Option<u16>,
    pub graphql_type: Option<String>,
    /// GDP-FR-CJVB: the wait that GitHub named, where it named one.
    pub named_wait: Option<Duration>,
}

impl Fault {
    pub fn new(code: &str) -> Self {
        Fault { code: code.to_string(), status: None, graphql_type: None, named_wait: None }
    }

    /// GDP-FR-CJVB: whether a resend can succeed.
    pub fn temporary(&self) -> bool {
        matches!(self.code.as_str(), ERR_RATE_LIMITED | ERR_UNAVAILABLE | ERR_GITHUB_UNREACHABLE)
    }

    /// The code that the caller gets. A refusal names its status after `#`, and
    /// a rate limit names the seconds of its wait, so the message can name them
    /// (GDP-FR-MHKY, GTC-FR-HZXW).
    pub fn wire(&self) -> String {
        match (self.code.as_str(), self.status, self.named_wait) {
            (ERR_REQUEST_FAILED, Some(status), _) => format!("{ERR_REQUEST_FAILED}#{status}"),
            (ERR_RATE_LIMITED, _, Some(wait)) => format!("{ERR_RATE_LIMITED}#{}", wait.as_secs()),
            _ => self.code.clone(),
        }
    }
}

/// GDP-FR-MHKY: the type of a 4xx or 5xx answer. `now` is the current Unix
/// time in seconds, which `x-ratelimit-reset` is measured against. Pure.
pub fn status_fault(answer: &Answer, now: u64) -> Fault {
    let status = answer.status;
    let limit = limit_of(status, |name| answer.header(name), &answer.body, now);
    let code = if limit.is_some() {
        ERR_RATE_LIMITED
    } else if matches!(status, 500 | 502 | 503 | 504) {
        ERR_UNAVAILABLE
    } else {
        ERR_REQUEST_FAILED
    };
    let named_wait = match limit {
        Some(limit) => Some(answer.wait_of(limit, now)),
        None if code == ERR_UNAVAILABLE => answer
            .header("retry-after")
            .and_then(|v| v.trim().parse::<u64>().ok())
            .map(Duration::from_secs),
        None => None,
    };
    Fault { code: code.to_string(), status: Some(status), graphql_type: None, named_wait }
}

/// GDP-FR-MHKY: the type of a request that gave no answer. A TLS refusal
/// keeps its own code and is not temporary. A request that the gate held names
/// the rest of its hold, from `now`. Pure.
pub fn transport_fault(error: &crate::http::HttpError, now: u64) -> Fault {
    if let crate::http::HttpError::GithubLimited(until) = error {
        let rest = Duration::from_secs(until.saturating_sub(now).max(1));
        return Fault { named_wait: Some(rest), ..Fault::new(ERR_RATE_LIMITED) };
    }
    match error.tls_wire() {
        Some(wire) => Fault::new(&wire),
        None => Fault::new(ERR_GITHUB_UNREACHABLE),
    }
}

/// GDP-FR-MHKY: a GraphQL answer whose errors name a rate limit. `value` is the
/// body of `answer`. Pure.
pub fn graphql_fault(value: &Value, answer: &Answer, now: u64) -> Option<Fault> {
    names_graphql_limit(value).then(|| Fault {
        code: ERR_RATE_LIMITED.to_string(),
        status: Some(200),
        graphql_type: Some("RATE_LIMITED".to_string()),
        named_wait: Some(answer.wait_of(limit_of_graphql(|name| answer.header(name), now), now)),
    })
}

/// GDP-FR-WMQK: which failures send a request again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resend {
    /// A read, or a write with the same result when sent twice: each
    /// temporary failure.
    Always,
    /// A create: a rate limit only.
    OnRateLimit,
    /// GDP-FR-WMQK: no resend. The lookup inside the resend of a create uses
    /// it, so the waits of the create bound the whole call.
    Never,
}

impl Resend {
    fn allows(self, fault: &Fault) -> bool {
        match self {
            Resend::Always => fault.temporary(),
            Resend::OnRateLimit => fault.code == ERR_RATE_LIMITED,
            Resend::Never => false,
        }
    }
}

/// GDP-FR-CJVB: the wait before attempt `next` (2 for the first resend).
/// `fraction` is a random value in `[0, 1]`. Pure.
pub fn wait_before(next: u32, fraction: f64, named: Option<Duration>) -> Duration {
    let step = next.saturating_sub(2).min(16);
    let limit = FIRST_LIMIT.saturating_mul(1u32 << step).min(LIMIT_CEILING);
    let random = limit.mul_f64(fraction.clamp(0.0, 1.0));
    match named {
        Some(named) => random.max(named),
        None => random,
    }
}

/// GDP-FR-CJVB: the clock, the sleep, and the random source of the resends.
/// A test replaces it, so no test waits for a real backoff.
pub trait Pacer: Send + Sync {
    fn sleep(&self, wait: Duration);
    /// A random value in `[0, 1]`.
    fn fraction(&self) -> f64;
    /// The Unix time in seconds.
    fn now(&self) -> u64;
}

/// The production pacer.
pub struct RealPacer;

impl Pacer for RealPacer {
    fn sleep(&self, wait: Duration) {
        std::thread::sleep(wait);
    }

    fn fraction(&self) -> f64 {
        crate::backoff::JitterSource::fraction(&crate::backoff::SystemJitter)
    }

    fn now(&self) -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }
}

/// GDP-FR-CZSY: what one failed attempt reports. It holds no body, no title,
/// no token, and no URL query.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttemptRecord {
    pub operation: &'static str,
    pub code: String,
    pub status: Option<u16>,
    pub graphql_type: Option<String>,
    pub attempt: u32,
    /// The wait before the next attempt, or `None` where no attempt follows.
    pub wait: Option<Duration>,
}

/// GDP-FR-CZSY: where the records of failed attempts go.
pub type AttemptLog = std::sync::Arc<dyn Fn(&AttemptRecord) + Send + Sync>;

impl GithubTracker {
    /// GDP-FR-CJVB, GDP-FR-WMQK: run `call` until it succeeds, it fails with a
    /// failure that `resend` does not send again, or `MAX_ATTEMPTS` attempts
    /// are made. The error is the wire code of the last failure.
    pub(super) fn resending<T>(
        &self,
        operation: &'static str,
        resend: Resend,
        mut call: impl FnMut(u32) -> Result<T, Fault>,
    ) -> Result<T, Fault> {
        let mut attempt = 1;
        let mut waited = Duration::ZERO;
        loop {
            let fault = match call(attempt) {
                Ok(value) => return Ok(value),
                Err(fault) => fault,
            };
            let near = fault.named_wait.is_none_or(|wait| wait <= NAMED_CEILING);
            let again = attempt < MAX_ATTEMPTS && near && resend.allows(&fault);
            let wait = again
                .then(|| wait_before(attempt + 1, self.pacer.fraction(), fault.named_wait))
                .filter(|wait| waited + *wait <= WAIT_BUDGET);
            waited += wait.unwrap_or_default();
            self.report(AttemptRecord {
                operation,
                code: fault.code.clone(),
                status: fault.status,
                graphql_type: fault.graphql_type.clone(),
                attempt,
                wait,
            });
            match wait {
                Some(wait) => self.pacer.sleep(wait),
                None => return Err(fault),
            }
            attempt += 1;
        }
    }

    fn report(&self, record: AttemptRecord) {
        if let Some(log) = &self.attempt_log {
            log(&record);
        }
    }
}

#[cfg(test)]
#[path = "retry_tests.rs"]
mod tests;
