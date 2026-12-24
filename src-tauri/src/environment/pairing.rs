//! Pairing codes (RNC-FR-PAIR).

use base64::Engine as _;
use serde::{Deserialize, Serialize};

const PREFIX: &str = "synthesis-pair-";
pub const VALID_MS: u64 = 10 * 60_000;
const MOST_WRONG: u32 = 5;

/// What the author carries from the host to a new laptop. It has no `Debug`, so
/// no log can hold it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Code {
    pub addresses: Vec<String>,
    pub port: u16,
    pub environment: String,
    pub secret: String,
}

impl Code {
    pub fn to_text(&self) -> String {
        let json = serde_json::to_vec(self).unwrap_or_default();
        format!("{PREFIX}{}", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(json))
    }

    /// Read what the author pasted, with any white space around or inside it.
    pub fn from_text(text: &str) -> Option<Self> {
        let text: String = text.split_whitespace().collect();
        let encoded = text.strip_prefix(PREFIX)?;
        let json = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(encoded).ok()?;
        serde_json::from_slice(&json).ok()
    }
}

struct Open {
    secret: String,
    until_ms: u64,
    wrong: u32,
}

/// The one code that a service accepts.
#[derive(Default)]
pub struct Book(Option<Open>);

impl Book {
    /// A new code ends the one before it.
    pub fn open(&mut self, now_ms: u64) -> String {
        let secret = super::tls::random_text(20);
        self.0 = Some(Open { secret: secret.clone(), until_ms: now_ms + VALID_MS, wrong: 0 });
        secret
    }

    /// Whether the secret pairs one laptop. It then pairs no other one.
    pub fn take(&mut self, secret: &str, now_ms: u64) -> bool {
        let Some(open) = &mut self.0 else { return false };
        if now_ms >= open.until_ms {
            self.0 = None;
            return false;
        }
        if same(secret.as_bytes(), open.secret.as_bytes()) {
            self.0 = None;
            return true;
        }
        open.wrong += 1;
        if open.wrong >= MOST_WRONG {
            self.0 = None;
        }
        false
    }
}

/// A comparison whose time does not depend on where the two differ.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |all, (a, b)| all | (a ^ b)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    // RNC-FR-PAIR: a code is good for one laptop, for ten minutes, and for a few
    // wrong tries.
    #[test]
    fn a_code_pairs_one_laptop_in_time() {
        let mut book = Book::default();
        assert!(!book.take("", 0), "no code is open");

        let secret = book.open(0);
        assert!(!book.take("wrong", 1));
        assert!(book.take(&secret, VALID_MS - 1));
        assert!(!book.take(&secret, VALID_MS - 1), "used");

        let secret = book.open(0);
        assert!(!book.take(&secret, VALID_MS), "too late");

        let secret = book.open(0);
        for _ in 0..MOST_WRONG {
            assert!(!book.take("wrong", 1));
        }
        assert!(!book.take(&secret, 1), "too many wrong secrets");

        let first = book.open(0);
        let second = book.open(0);
        assert!(!book.take(&first, 1) && book.take(&second, 1), "the last code counts");
    }

    #[test]
    fn a_pasted_code_reads_back() {
        let code = Code {
            addresses: vec!["192.0.2.7".to_string(), "box.local".to_string()],
            port: 7421,
            environment: "ab12".to_string(),
            secret: "s".to_string(),
        };
        let text = code.to_text();
        let (start, end) = text.split_at(30);
        assert!(Code::from_text(&format!("  {start}\n {end}\n")) == Some(code));
        assert!(Code::from_text("synthesis-pair-???").is_none());
        assert!(Code::from_text("hello").is_none());
    }
}
