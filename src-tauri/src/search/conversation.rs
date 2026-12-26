//! The hits of the Dashboard conversation (SCC-FR-YRGR, SCC-FR-XDQY).
//!
//! Each mode searches the comments of the open discussion of the surface
//! `floor`. The hits come before the hits of the files, the newest first, and
//! they do not count in the limit of the files.

use std::borrow::Cow;
use std::collections::HashMap;
use std::time::Instant;

use super::{
    snippet_for, MatchKind, Matcher, SearchGroup, SearchHit, SearchMode, SearchResultsPayload,
    SearchScope, SearchSink,
};
use crate::comments::{self, Comment, FactorySurface, Participant};
use crate::conversation::topics;
use crate::log_fields;
use crate::logging::{log_debug, Domain, LogSink, BUFFER};

/// SCC-FR-XDQY: the most hits of a `capped` search.
pub const CAPPED_HITS: usize = 20;

const TOPIC_OPEN: &str = "<topic>";
const TOPIC_CLOSE: &str = "</topic>";

/// SCC-FR-YRGR: what a comment must hold.
pub(super) enum Wanted<'a> {
    /// A literal mode: a match in one line of the visible text.
    Match(&'a Matcher),
    /// The semantic mode: every word, in any order and case.
    Words(Vec<Matcher>),
}

impl<'a> Wanted<'a> {
    pub(super) fn of(query: &str, mode: SearchMode, matcher: &'a Matcher) -> Self {
        if mode != SearchMode::Semantic {
            return Wanted::Match(matcher);
        }
        let words = query.split_whitespace();
        Wanted::Words(words.map(|word| Matcher::Insensitive(word.to_lowercase())).collect())
    }

    /// The snippet of the first match in `text`, or `None` where the text does
    /// not hold what is wanted.
    fn snippet(&self, text: &str) -> Option<String> {
        let first = match self {
            Wanted::Match(matcher) => *matcher,
            Wanted::Words(words) => {
                words.first().filter(|_| words.iter().all(|word| word.is_match(text)))?
            }
        };
        text.lines().find_map(|line| {
            let (start, length) = first.find(line)?;
            Some(snippet_for(line, line[..start].chars().count(), length))
        })
    }
}

/// SCC-FR-XDQY: the body as the author reads it: no spoken tag, and in a comment
/// of an agent no topic tag. An older comment can hold one, and a tag with no
/// end runs to the end of the body.
fn visible_text(comment: &Comment) -> Cow<'_, str> {
    let is_agent = matches!(comment.author, Participant::Agent { .. });
    if !is_agent || !comment.body.contains(TOPIC_OPEN) {
        return comments::visible_body(&comment.body);
    }
    let mut kept = String::with_capacity(comment.body.len());
    let mut rest = comment.body.as_str();
    while let Some((before, after)) = rest.split_once(TOPIC_OPEN) {
        kept.push_str(before);
        rest = after.split_once(TOPIC_CLOSE).map_or("", |(_, tail)| tail);
    }
    kept.push_str(rest);
    Cow::Owned(comments::visible_body(&kept).into_owned())
}

fn author_of(comment: &Comment) -> String {
    match &comment.author {
        Participant::Agent { handle, .. } => handle.clone(),
        Participant::Human { login, display_name, .. } => {
            display_name.clone().unwrap_or_else(|| login.clone())
        }
    }
}

/// SCC-FR-YRGR, SCC-FR-XDQY: at most one hit for each comment, the newest first.
/// `comments` are in order of time.
pub(super) fn hits_of(
    comments: &[Comment],
    topics: &HashMap<String, String>,
    wanted: &Wanted<'_>,
    scope: SearchScope,
) -> Vec<SearchHit> {
    let limit = match scope {
        SearchScope::Capped => CAPPED_HITS,
        SearchScope::Full => usize::MAX,
    };
    comments
        .iter()
        .rev()
        .filter(|comment| !crate::conversation::answering::is_for_agent_alone(comment))
        .filter_map(|comment| Some((comment, wanted.snippet(&visible_text(comment))?)))
        .take(limit)
        .enumerate()
        .map(|(rank, (comment, snippet))| {
            let author = author_of(comment);
            SearchHit {
                id: comment.id.clone(),
                name: author.clone(),
                path: String::new(),
                ordinal: rank as u64,
                group: SearchGroup::Conversation,
                match_kind: MatchKind::Content,
                subtype: None,
                edit_context: None,
                line: None,
                snippet: Some(snippet),
                document_id: None,
                draft_id: None,
                comment_id: Some(comment.id.clone()),
                author: Some(author),
                at: Some(comment.created_at.clone()),
                // TPL-FR-FOUI: the title of the topic of the comment.
                topic: comment.topic_id.as_ref().and_then(|id| topics.get(id).cloned()),
            }
        })
        .collect()
}

/// SCC-FR-YRGR: search the Dashboard conversation and emit its hits. A project
/// that has none gives no hit.
pub(super) fn run<S: LogSink + Clone + Send + 'static>(
    log: &S,
    sink: &dyn SearchSink,
    search_id: &str,
    store: &crate::fs::RootFs,
    (query, mode, matcher): (&str, SearchMode, &Matcher),
    scope: SearchScope,
) {
    let started = Instant::now();
    let found = comments::find_open_factory_discussion(store, FactorySurface::Floor, None);
    let comments = found.map(|discussion| discussion.comments).unwrap_or_default();
    let topics: HashMap<String, String> =
        topics::read(store).into_iter().map(|topic| (topic.id, topic.title)).collect();
    let hits = hits_of(&comments, &topics, &Wanted::of(query, mode, matcher), scope);
    // SCC-FR-XDQY: counts alone, and never the query or a text.
    log_debug(
        log,
        &BUFFER,
        &[Domain::Backend],
        "the conversation was searched",
        log_fields! {
            "searchId" => search_id,
            "comments" => comments.len(),
            "hits" => hits.len(),
            "ms" => started.elapsed().as_millis() as u64,
        },
    );
    if !hits.is_empty() {
        sink.results(&SearchResultsPayload { search_id: search_id.to_string(), hits });
    }
}
