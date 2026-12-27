//! The `model` adapter of `MemoryReviewer` (MEM-FR-WIKJ, MEM-FR-MQNA): one call
//! of the background model of the default agent with no tools, whose reply is JSON.

use super::*;
use crate::agent_memory::model::{Draft, Kind, MemoryEntry, Scope};
use crate::agent_memory::ports::{MemoryReviewer, ReviewChange, ReviewComment, Reviewed};

/// MEM-FR-WIKJ: the prompt of the call, compiled into the binary.
pub const MEMORY_REVIEW_PROMPT_TEMPLATE: &str =
    include_str!("../../../resources/prompts/memory-review.md");

const REVIEW_LIMIT: Duration = Duration::from_secs(120);

pub(crate) fn memory_reviewer<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    factory_discussion: Option<String>,
) -> Arc<dyn MemoryReviewer>
where
    tauri::AppHandle<R>: crate::logging::LogSink + Clone + Send + 'static,
{
    Arc::new(ModelReviewer { app, factory_discussion })
}

struct ModelReviewer<R: tauri::Runtime> {
    app: tauri::AppHandle<R>,
    /// The Factory discussion that the call counts for (MEM-FR-KWVT).
    factory_discussion: Option<String>,
}

/// One change, as the model writes it.
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
enum Written {
    Add {
        scope: Scope,
        kind: Kind,
        title: String,
        body: String,
        #[serde(default)]
        replaces: Vec<String>,
    },
    Revise {
        id: String,
        #[serde(default)]
        title: Option<String>,
        #[serde(default)]
        body: Option<String>,
    },
    Retire {
        id: String,
    },
}

/// One change with the words that it rests on.
#[derive(Deserialize)]
struct Quoted {
    #[serde(flatten)]
    change: Written,
    #[serde(default)]
    author_words: String,
}

/// The changes of a reply. A change that does not read is left out; a reply
/// with no list at all is a failure.
pub(super) fn changes_of(reply: &str) -> Option<Vec<Reviewed>> {
    let object = reply.get(reply.find('{')?..=reply.rfind('}')?)?;
    let value: serde_json::Value = serde_json::from_str(object).ok()?;
    let written = value.get("changes")?.as_array()?.iter();
    let changes = written.filter_map(|change| serde_json::from_value(change.clone()).ok());
    Some(
        changes
            .map(|Quoted { change, author_words }| {
                let change = match change {
                    Written::Add { scope, kind, title, body, replaces } => ReviewChange::Add {
                        scope,
                        draft: Draft { kind, title, body, sources: Vec::new(), expires_at: None },
                        replaces,
                    },
                    Written::Revise { id, title, body } => ReviewChange::Revise { id, title, body },
                    Written::Retire { id } => ReviewChange::Retire { id },
                };
                Reviewed { change, author_words }
            })
            .collect(),
    )
}

fn input_of(said: &[ReviewComment], related: &[MemoryEntry]) -> Vec<InputSection> {
    let comment = |c: &ReviewComment| {
        let writer = if c.by_author { "the author" } else { "an agent" };
        format!("[{}] {} ({writer}):\n{}", c.at, c.author, c.text)
    };
    let entry = |e: &MemoryEntry| {
        let (scope, kind) = (e.scope.as_str(), e.kind.as_str());
        format!("- [{}] {scope} {kind} - {}: {}", e.id, e.title, e.body)
    };
    let comments: Vec<String> = said.iter().map(comment).collect();
    let entries: Vec<String> = related.iter().map(entry).collect();
    vec![
        section("comments", Vec::new(), comments.join("\n\n")),
        section("entries", Vec::new(), entries.join("\n")),
    ]
}

impl<R: tauri::Runtime> MemoryReviewer for ModelReviewer<R>
where
    tauri::AppHandle<R>: crate::logging::LogSink + Clone + Send + 'static,
{
    fn review(
        &self,
        said: &[ReviewComment],
        related: &[MemoryEntry],
    ) -> Result<Vec<Reviewed>, String> {
        let call = BackgroundCall {
            prompt: MEMORY_REVIEW_PROMPT_TEMPLATE,
            input: input_of(said, related),
            limit: REVIEW_LIMIT,
            // MEM-FR-KWVT.
            spent_on: self.factory_discussion.as_deref(),
        };
        let reply = ask_background(&self.app, call)?;
        changes_of(&reply).ok_or_else(|| "the reply could not be read".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // MEM-FR-WIKJ: the changes of a reply, with text around the object and with
    // one change that does not read.
    #[test]
    fn a_reply_gives_its_changes_and_leaves_out_one_that_does_not_read() {
        let reply = "Here:\n```json\n{ \"changes\": [\
            { \"action\": \"add\", \"scope\": \"author\", \"kind\": \"preference\", \"title\": \"T\", \"body\": \"B\" },\
            { \"action\": \"erase\", \"id\": \"x\" },\
            { \"action\": \"revise\", \"id\": \"a\", \"body\": \"New\" },\
            { \"action\": \"retire\", \"id\": \"b\", \"author_words\": \"Drop it\" } ] }\n```";
        let changes = changes_of(reply).expect("the changes");
        assert_eq!(changes.len(), 3);
        assert!(matches!(&changes[0].change, ReviewChange::Add { scope: Scope::Author, .. }));
        let revised =
            ReviewChange::Revise { id: "a".into(), title: None, body: Some("New".into()) };
        assert_eq!(changes[1].change, revised);
        assert_eq!(changes[2].change, ReviewChange::Retire { id: "b".into() });
        assert_eq!(changes[2].author_words, "Drop it");
        assert_eq!(changes_of("{ \"changes\": [] }"), Some(Vec::new()));
        assert_eq!(changes_of("Nothing to save."), None);
    }
}
