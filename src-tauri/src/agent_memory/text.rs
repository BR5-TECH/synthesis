//! Rules on plain text: the words of a text, if two entries are about one
//! subject, and if a text looks like a credential.

use std::collections::{BTreeMap, BTreeSet};

/// Words that say nothing about the subject of an entry.
const COMMON: [&str; 54] = [
    "the", "and", "for", "that", "this", "with", "are", "was", "were", "not", "but", "has", "have",
    "had", "its", "from", "into", "each", "all", "any", "can", "will", "would", "should", "must",
    "may", "our", "your", "their", "they", "them", "you", "who", "what", "when", "where", "which",
    "how", "why", "than", "then", "there", "here", "also", "only", "one", "use", "uses", "used",
    "wants", "want", "author", "project", "does",
];

/// Words of a talk that name no subject, as `stem` leaves them. A question about
/// something holds another word too.
const SMALL_TALK: [&str; 65] = [
    "about", "again", "agree", "answer", "ask", "back", "because", "been", "before", "better",
    "change", "check", "come", "could", "decid", "did", "didn", "don", "done", "even", "evening",
    "first", "get", "give", "good", "great", "hello", "just", "know", "let", "like", "look",
    "make", "more", "morn", "much", "need", "new", "next", "nice", "now", "okay", "open", "other",
    "please", "right", "said", "same", "say", "see", "show", "some", "start", "still", "tell",
    "thank", "thing", "think", "today", "too", "very", "work", "write", "yes", "yet",
];

/// The words of a text that carry its subject, in lower case, with a plural or
/// a verb ending taken off. Each one stands one time, in the order of the text.
pub fn words_in_order(text: &str) -> Vec<String> {
    let mut seen = BTreeSet::new();
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| word.chars().count() > 2 && !COMMON.contains(word))
        .map(stem)
        .filter(|word| seen.insert(word.clone()))
        .collect()
}

pub fn words(text: &str) -> BTreeSet<String> {
    words_in_order(text).into_iter().collect()
}

fn stem(word: &str) -> String {
    for ending in ["ing", "ed", "es", "s"] {
        if let Some(rest) = word.strip_suffix(ending) {
            if rest.chars().count() > 3 {
                return rest.to_string();
            }
        }
    }
    word.to_string()
}

/// How many words two texts share, and that count as a part of the smaller one.
fn overlap(a: &BTreeSet<String>, b: &BTreeSet<String>) -> (usize, f64) {
    let shared = a.intersection(b).count();
    let smaller = a.len().min(b.len());
    (shared, if smaller == 0 { 0.0 } else { shared as f64 / smaller as f64 })
}

/// MEM-FR-DUSQ: which entries are about a question, from their words.
pub struct About {
    asked: BTreeSet<String>,
    /// How many entries hold a word of the question.
    held_by: BTreeMap<String, usize>,
}

/// MEM-FR-DUSQ: a word that at most this many entries hold says enough alone.
const RARE: usize = 2;

impl About {
    /// `entries` are the titles and the bodies of all entries that can match.
    pub fn new<'a>(question: &str, entries: impl Iterator<Item = (&'a str, &'a str)>) -> About {
        let asked: BTreeSet<String> = words(question)
            .into_iter()
            .filter(|word| !SMALL_TALK.contains(&word.as_str()))
            .collect();
        let mut held_by = BTreeMap::new();
        for (title, body) in entries {
            for word in words(&format!("{title} {body}")).intersection(&asked) {
                *held_by.entry(word.clone()).or_default() += 1;
            }
        }
        About { asked, held_by }
    }

    pub fn holds(&self, title: &str, body: &str) -> bool {
        let entry = words(&format!("{title} {body}"));
        let shared: Vec<&String> = entry.intersection(&self.asked).collect();
        let alone = self.held_by.len() == 1;
        shared.len() >= 2 || shared.iter().any(|word| alone || self.held_by[*word] <= RARE)
    }
}

/// MEM-FR-BMZB: whether two entries are about one subject, from their words.
/// A store that knows the meaning of a text can add to this rule.
pub fn same_subject((title, body): (&str, &str), (other, other_body): (&str, &str)) -> bool {
    let (shared, part) = overlap(&words(title), &words(other));
    if shared >= 2 && part >= 0.6 {
        return true;
    }
    let whole = |title: &str, body: &str| words(&format!("{title} {body}"));
    let (shared, part) = overlap(&whole(title, body), &whole(other, other_body));
    shared >= 3 && part >= 0.5
}

/// DRM-FR-EFKR: whether a new entry says again what the author took back. It is wider than
/// [`same_subject`], because a refused save costs less than a rule that comes back.
pub fn says_again((title, body): (&str, &str), (old, old_body): (&str, &str)) -> bool {
    let (shared, part) =
        overlap(&words(&format!("{title} {body}")), &words(&format!("{old} {old_body}")));
    same_text(body, old_body) || (shared >= 2 && part >= 0.5)
}

/// Whether a comment holds these words, whatever their case and their spaces.
/// The words must say something: 12 characters or more, or the whole comment.
pub fn quotes(comment: &str, words: &str) -> bool {
    let plain = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let (comment, words) = (plain(comment), plain(words));
    !words.is_empty()
        && comment.contains(&words)
        && (words.chars().count() >= 12 || words.len() == comment.len())
}

/// Two texts that differ in case, space, and the last full stop alone.
pub fn same_text(a: &str, b: &str) -> bool {
    let plain = |text: &str| {
        text.split_whitespace().collect::<Vec<_>>().join(" ").trim_end_matches('.').to_lowercase()
    };
    plain(a) == plain(b)
}

/// Starts of the keys and the tokens that services give out.
const KEY_STARTS: [&str; 16] = [
    "sk-",
    "sk_",
    "pk_live_",
    "rk_live_",
    "ghp_",
    "gho_",
    "ghs_",
    "ghu_",
    "ghr_",
    "github_pat_",
    "glpat-",
    "xoxb-",
    "xoxp-",
    "xapp-",
    "AIza",
    "AKIA",
];
/// Words that name a secret, before a value.
const SECRET_NAMES: [&str; 8] =
    ["password", "passwd", "secret", "token", "api_key", "apikey", "api-key", "private_key"];

/// MEM-FR-ZSLS: whether a text holds something that looks like a credential.
pub fn looks_like_credential(text: &str) -> bool {
    if text.contains("-----BEGIN ") && text.contains("PRIVATE KEY") {
        return true;
    }
    let is_part = |c: char| c.is_ascii_alphanumeric() || "-_.+/=".contains(c);
    let runs = || text.split(|c: char| !is_part(c)).filter(|run| !run.is_empty());
    runs().any(|run| {
        KEY_STARTS.iter().any(|start| run.starts_with(start) && run.len() >= start.len() + 12)
            || (run.starts_with("eyJ") && run.matches('.').count() == 2 && run.len() > 40)
            || is_random(run)
    }) || has_named_secret(text)
}

/// A long run with no word in it: mixed case and digits, and no path. A key of
/// 40 characters or more can hold a `/`, as the ones of AWS do.
fn is_random(run: &str) -> bool {
    let has = |test: fn(&char) -> bool| run.chars().filter(test).count();
    run.len() >= if run.contains('/') { 40 } else { 32 }
        && !run.contains('.')
        && has(char::is_ascii_digit) >= 4
        && has(char::is_ascii_uppercase) >= 4
        && has(char::is_ascii_lowercase) >= 4
}

/// `password: hunter22`, `API_KEY=abc123def`.
fn has_named_secret(text: &str) -> bool {
    let lower = text.to_lowercase();
    SECRET_NAMES.iter().any(|name| {
        lower.match_indices(name).any(|(at, _)| {
            let rest = lower[at + name.len()..].trim_start_matches(['"', '\'', '`', ' ']);
            let is = rest.strip_prefix([':', '=']).or_else(|| rest.strip_prefix("is "));
            let Some(rest) = is else { return false };
            let value = rest.trim_start_matches(['"', '\'', '`', ' ']);
            let value: String = value
                .chars()
                .take_while(|c| !c.is_whitespace() && !"\"'`,;".contains(*c))
                .collect();
            let has = |test: fn(char) -> bool| value.chars().any(test);
            value.len() >= 6 && has(|c| c.is_ascii_digit()) && has(char::is_alphabetic)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // MEM-FR-ZSLS.
    #[test]
    fn a_credential_is_found_and_an_ordinary_sentence_is_not() {
        for sample in [
            "The key is sk-or-v1-0123456789abcdef0123",
            "Use ghp_abcdefghijklmnop0123456789 for the push.",
            "-----BEGIN OPENSSH PRIVATE KEY-----",
            "API_KEY=a1b2c3d4",
            "the password: \"hunter22\"",
            "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.abcDEF123456",
            "aB3dE5fG7hJ9kL1mN3pQ5rS7tU9vW1xY3z",
            "wJalrXUtnFEMI/K7MDENG/bPxRfiCY1234567890KEY",
            "The token is abc123def.",
        ] {
            assert!(looks_like_credential(sample), "{sample}");
        }
        for text in [
            "The author wants short answers with one recommendation.",
            "A token of the ACP server changes at each start.",
            "The secret vault keeps one entry for all secrets.",
            "The rule is in specifications/core/MEM-agent-memory.md MEM-FR-ZSLS.",
            "Commit 7187e9325f4a4d1f0c1e2b3a4d5e6f708192a3b4 starts the branch.",
            "The skill sk-learn is not used.",
            "The token is 32 characters long, and the secret is safe.",
            "The password is typed two times.",
        ] {
            assert!(!looks_like_credential(text), "{text}");
        }
    }

    // MRT-FR-CWBM.
    #[test]
    fn a_quote_is_a_whole_comment_or_a_part_that_says_something() {
        let comment = "Please forget  where I live.";
        assert!(quotes(comment, "forget where I LIVE") && quotes("Forget it", "forget it"));
        for words in ["", "forget", "where", "forget where they live"] {
            assert!(!quotes(comment, words), "{words}");
        }
    }

    // MEM-FR-BMZB.
    #[test]
    fn two_entries_about_one_subject_are_similar_whatever_they_say() {
        let base = ("Payment provider", "Payments go through Stripe in every region.");
        for (title, body) in [
            ("Payment providers", "We moved to Adyen."),
            ("Money", "In each region, payments go through Adyen and not through Stripe."),
        ] {
            assert!(same_subject(base, (title, body)), "{title}");
        }
        for (title, body) in [
            ("Provider of the models", "The project uses OpenRouter."),
            ("Release day", "Releases go out on Tuesday."),
        ] {
            assert!(!same_subject(base, (title, body)), "{title}");
        }
    }
}
