//! Reciprocal Rank Fusion (EMB-FR-NJYA, EMB-FR-IFWD).

use std::collections::BTreeMap;

/// EMB-FR-NJYA: the usual constant of Reciprocal Rank Fusion.
pub const RRF_K: f64 = 60.0;

/// EMB-FR-NJYA: what a rank of the vector list counts against one of the BM25 list.
pub const VECTOR_WEIGHT: f64 = 0.25;

/// One fused chunk.
#[derive(Clone, Debug, PartialEq)]
pub struct Fused {
    pub chunk_id: String,
    pub score: f64,
    /// The 1-based rank in the BM25 list, when that list holds the chunk.
    pub bm25_rank: Option<usize>,
}

/// EMB-FR-NJYA, EMB-FR-IFWD: fuse two ranked lists of chunk IDs, best first.
///
/// A chunk's score is the sum of `1 / (60 + rank)` over the lists that hold
/// it, times
/// [`VECTOR_WEIGHT`] for the vector list. Equal scores are ordered by BM25 rank — a chunk the BM25 list does not
/// hold comes after one it does — and then by chunk ID.
pub fn fuse(bm25: &[String], vector: &[String]) -> Vec<Fused> {
    let mut by_id: BTreeMap<&str, Fused> = BTreeMap::new();
    for (list, weight, is_bm25) in [(bm25, 1.0, true), (vector, VECTOR_WEIGHT, false)] {
        let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
        for (index, chunk_id) in list.iter().enumerate() {
            let rank = index + 1;
            // A list holds a chunk once; a repeat in the same list adds nothing.
            if !seen.insert(chunk_id.as_str()) {
                continue;
            }
            let entry = by_id.entry(chunk_id.as_str()).or_insert_with(|| Fused {
                chunk_id: chunk_id.clone(),
                score: 0.0,
                bm25_rank: None,
            });
            entry.score += weight / (RRF_K + rank as f64);
            if is_bm25 {
                entry.bm25_rank = Some(rank);
            }
        }
    }
    let mut fused: Vec<Fused> = by_id.into_values().collect();
    fused.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.bm25_rank.unwrap_or(usize::MAX).cmp(&b.bm25_rank.unwrap_or(usize::MAX)))
            .then_with(|| a.chunk_id.cmp(&b.chunk_id))
    });
    fused
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    // EMB-FR-NJYA: the fused score is the sum of weighted reciprocal ranks with k = 60. The best
    // hit of the vectors stands after the best ones of the words.
    #[test]
    fn scores_are_sums_of_reciprocal_ranks() {
        let fused = fuse(&ids(&["a", "b"]), &ids(&["b", "c"]));
        let b = fused.iter().find(|f| f.chunk_id == "b").unwrap();
        assert!((b.score - (1.0 / 62.0 + 0.25 / 61.0)).abs() < 1e-12);
        assert_eq!(fused[0].chunk_id, "b", "a chunk both lists hold ranks first");
        assert_eq!(fused[2].chunk_id, "c");
        let a = fused.iter().find(|f| f.chunk_id == "a").unwrap();
        assert!((a.score - 1.0 / 61.0).abs() < 1e-12);
    }

    // EMB-FR-IFWD: equal scores order by BM25 rank, then by chunk ID. Rank 184 of the words
    // counts as much as rank 1 of the vectors: 1/244 is 0.25/61.
    #[test]
    fn ties_order_by_bm25_rank_then_chunk_id() {
        let words: Vec<String> = (1..=184).map(|rank| format!("w{rank:03}")).collect();
        let fused = fuse(&words, &ids(&["a"]));
        let last: Vec<&str> = fused[183..].iter().map(|f| f.chunk_id.as_str()).collect();
        assert_eq!(last, ["w184", "a"]);
        assert_eq!(fused[183].score, fused[184].score);
        let only_vector = fuse(&[], &ids(&["z", "y"]));
        assert_eq!(only_vector[0].chunk_id, "z");
        assert_eq!(only_vector[0].bm25_rank, None);
    }

    // EMB-FR-NJYA: a chunk that a list holds twice counts once.
    #[test]
    fn a_repeated_chunk_counts_once_per_list() {
        let fused = fuse(&ids(&["a"]), &ids(&["a", "a"]));
        assert!((fused[0].score - 1.25 / 61.0).abs() < 1e-12);
    }

    // EMB-FR-BWTI: with no vector list the BM25 order is kept.
    #[test]
    fn an_empty_vector_list_keeps_the_bm25_order() {
        let fused = fuse(&ids(&["c", "a", "b"]), &[]);
        assert_eq!(fused.iter().map(|f| f.chunk_id.as_str()).collect::<Vec<_>>(), ["c", "a", "b"]);
    }
}
