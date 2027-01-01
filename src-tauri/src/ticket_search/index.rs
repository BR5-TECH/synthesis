//! The ranking of the ticket index (TIX-FR-VLWF, TIX-FR-OZTH, TIX-FR-KCRW).
//!
//! The corpus is built in memory from the stored tickets. A search reads it and
//! needs no network.

use std::collections::{HashMap, HashSet};

use bm25::{Document, SearchEngine, SearchEngineBuilder};

use super::store::StoredTicket;
use super::TicketHit;
use crate::bm25_index::{chunk_text, detect_file_language, language_key, Words};

/// The least number of passages that each ranking gives to the fusion.
const RANK_POOL: usize = 100;

type Engine = SearchEngine<u32, u32, Words>;

/// One passage of one ticket.
struct Passage {
    ticket: usize,
    /// The part of the body, empty for a ticket with no body.
    text: String,
    /// The hash of the indexed text, which keys its vector.
    hash: String,
}

/// The passages of the stored tickets, ready to be ranked.
#[derive(Default)]
pub struct Corpus {
    tickets: Vec<StoredTicket>,
    passages: Vec<Passage>,
    engines: Vec<Engine>,
    by_hash: HashMap<String, Vec<u32>>,
}

impl Corpus {
    pub fn build(tickets: Vec<StoredTicket>) -> Corpus {
        let mut corpus = Corpus::default();
        let mut shards = HashMap::new();
        for (ticket, stored) in tickets.iter().enumerate() {
            // TIX-FR-VLWF: the passages of the specification search, each with
            // the title of its ticket.
            let mut chunks = chunk_text(&stored.body);
            if chunks.is_empty() {
                chunks.push(String::new());
            }
            let language = detect_file_language(&format!("{}\n{}", stored.title, stored.body));
            let shard =
                shards.entry(language_key(&language)).or_insert_with(|| (language, Vec::new()));
            for chunk in chunks {
                let id = corpus.passages.len() as u32;
                let indexed = format!("{}\n\n{chunk}", stored.title);
                let hash = crate::fs::sha256_bytes(indexed.as_bytes());
                corpus.by_hash.entry(hash.clone()).or_default().push(id);
                shard.1.push(Document::new(id, indexed));
                corpus.passages.push(Passage { ticket, text: chunk, hash });
            }
        }
        corpus.engines = shards
            .into_values()
            .map(|(language, documents)| {
                SearchEngineBuilder::with_tokenizer_and_documents(Words::of(language), documents)
                    .build()
            })
            .collect();
        corpus.tickets = tickets;
        corpus
    }

    /// The indexed text of the passage with this hash.
    pub fn indexed_text(&self, hash: &str) -> Option<String> {
        let passage = &self.passages[*self.by_hash.get(hash)?.first()? as usize];
        Some(format!("{}\n\n{}", self.tickets[passage.ticket].title, passage.text))
    }

    /// The number of passages that a ranking of `limit` tickets reads.
    pub fn pool(limit: usize) -> usize {
        limit.saturating_mul(10).max(RANK_POOL)
    }

    /// TIX-FR-OZTH, TIX-FR-KCRW: each ticket at most once, with its best
    /// passage, best first. `nearest` is the hashes of the nearest vectors,
    /// empty where the vector part does not work.
    pub fn search(&self, query: &str, nearest: &[String], limit: usize) -> Vec<TicketHit> {
        if query.trim().is_empty() || limit == 0 {
            return Vec::new();
        }
        let pool = Corpus::pool(limit);
        let mut words: Vec<(f32, u32)> = self
            .engines
            .iter()
            .flat_map(|engine| engine.search(query, Some(pool)))
            .map(|result| (result.score, result.document.id))
            .collect();
        words.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        words.truncate(pool);
        // The ids are padded, so that their text order is their number order.
        let id = |passage: u32| format!("{passage:010}");
        let words: Vec<String> = words.into_iter().map(|(_, passage)| id(passage)).collect();
        let vectors: Vec<String> = nearest
            .iter()
            .filter_map(|hash| self.by_hash.get(hash))
            .flatten()
            .map(|passage| id(*passage))
            .collect();
        let ranked = if vectors.is_empty() {
            words
        } else {
            crate::embeddings::rrf::fuse(&words, &vectors).into_iter().map(|f| f.chunk_id).collect()
        };
        let mut seen = HashSet::new();
        ranked
            .iter()
            .filter_map(|id| id.parse::<usize>().ok().and_then(|i| self.passages.get(i)))
            .filter(|passage| seen.insert(passage.ticket))
            .take(limit)
            .map(|passage| {
                let ticket = &self.tickets[passage.ticket];
                TicketHit {
                    number: ticket.number,
                    title: ticket.title.clone(),
                    state: ticket.state.clone(),
                    issue_type: ticket.issue_type.clone(),
                    url: ticket.url.clone(),
                    passage: passage.text.clone(),
                }
            })
            .collect()
    }

    /// The hash of each passage, once, in the order of the tickets.
    pub fn passage_hashes(&self) -> Vec<String> {
        let mut seen = HashSet::new();
        self.passages
            .iter()
            .filter(|p| seen.insert(p.hash.as_str()))
            .map(|p| p.hash.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ticket(number: u64, title: &str, body: &str) -> StoredTicket {
        StoredTicket { number, title: title.into(), body: body.into(), ..StoredTicket::default() }
    }

    fn numbers(hits: &[TicketHit]) -> Vec<u64> {
        hits.iter().map(|hit| hit.number).collect()
    }

    // TIX-FR-VLWF, TIX-FR-KCRW, TIX-FR-OZTH: one hit for each ticket with its
    // best passage, a ticket with no body is found by its title, the limit
    // holds, and the vector ranks join the BM25 ranks.
    #[test]
    fn a_ticket_is_ranked_once_with_its_best_passage() {
        let long = format!("# Start\n\n{}\n\n# End\n\nmargins margins", "filler ".repeat(600));
        let corpus = Corpus::build(vec![
            ticket(1, "Printing", &long),
            ticket(2, "Margins are lost", ""),
            ticket(3, "Dark theme", "The sidebar stays bright."),
        ]);
        assert!(corpus.passage_hashes().len() > 3, "the long body has more than one passage");

        let found = corpus.search("margins", &[], 5);
        assert_eq!(found.len(), 2);
        let long_hit = found.iter().find(|hit| hit.number == 1).unwrap();
        assert!(long_hit.passage.contains("margins"), "{}", long_hit.passage);
        assert_eq!(corpus.search("margins", &[], 1).len(), 1);

        // Ticket 3 shares no word with the query; only its vector is near.
        let near = crate::fs::sha256_bytes(b"Dark theme\n\nThe sidebar stays bright.");
        let fused = corpus.search("margins", &[near, "unknown".into()], 5);
        assert!(numbers(&fused).contains(&3), "{fused:?}");
    }
}
