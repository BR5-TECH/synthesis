//! The random source of a backoff schedule, shared by the retry of an agent
//! call (`CVL-conversation-loop.md` CVL-FR-19) and the resend of a GitHub
//! tracker request (`GDP-github-delivery-plan.md` GDP-FR-CJVB).

/// CVL-FR-19: the jitter source, a seam like the completion seam beside it.
///
/// Substituted wholesale under test so a schedule is asserted to the millisecond
/// rather than tolerated to a margin, which is also what lets a suite exercising
/// exhaustion run in the time three scripted failures take rather than three
/// real backoffs.
pub trait JitterSource: Send + Sync {
    /// A fraction in `[0, 1]`. Each schedule maps it onto its own range.
    fn fraction(&self) -> f64;
}

/// The production jitter: a xorshift seeded from the clock.
///
/// Deliberately not a cryptographic source and deliberately not a new
/// dependency — what is wanted is that two turns failing at the same instant do
/// not retry at the same instant, which any decorrelation achieves.
pub struct SystemJitter;

impl JitterSource for SystemJitter {
    fn fraction(&self) -> f64 {
        use std::time::{SystemTime, UNIX_EPOCH};
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.subsec_nanos() as u64 ^ (d.as_secs() << 17))
            .unwrap_or(0x9E37_79B9_7F4A_7C15);
        let mut x = seed | 1;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x >> 11) as f64 / (1u64 << 53) as f64
    }
}
