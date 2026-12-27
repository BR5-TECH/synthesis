//! The episodes of an agent (MEM-FR-HDVS to MEM-FR-LWOS), and the review of a
//! discussion or of a topic (MEM-FR-EJJB to MEM-FR-MCQZ).

use super::*;

/// MEM-FR-BMYZ, MEM-FR-HDVS.
const RECENT: usize = 8;
const RECENT_OF_ONE: usize = 2;
const RECENT_OF_MAIN: usize = 4;
const REQUEST_CHARS: usize = 300;
/// MEM-FR-HHZI.
const MAX_REVIEW_CHANGES: usize = 5;
const MAX_REVIEW_RELATED: usize = 20;

impl AgentMemory {
    /// MEM-FR-BMYZ, MEM-FR-HYEC: the newest work of other discussions, and then,
    /// for the main conversation, its own work that the history of the turn
    /// dropped.
    pub fn recent_work<'a>(&self, of: impl Into<RecentOf<'a>>) -> MemoryResult<Vec<Episode>> {
        let RecentOf { discussion_id, main_id, history_from } = of.into();
        if !self.is_on() {
            return Ok(Vec::new());
        }
        let mut out: Vec<Episode> = Vec::new();
        let mut own: Vec<Episode> = Vec::new();
        let newest = self
            .store(Scope::Project)?
            .recent_episodes(&self.owner, KEPT_EPISODES)
            .map_err(failed)?;
        for episode in newest {
            let id = episode.discussion_id.as_str();
            if id == discussion_id {
                let dropped = history_from.is_some_and(|from| episode.at.as_str() < from);
                if main_id == Some(id) && dropped && own.len() < RECENT {
                    own.push(episode);
                }
                continue;
            }
            let most = if main_id == Some(id) { RECENT_OF_MAIN } else { RECENT_OF_ONE };
            let of_one = out.iter().filter(|e| e.discussion_id == id).count();
            if of_one < most && out.len() < RECENT {
                out.push(episode);
            }
        }
        out.extend(own);
        Ok(out)
    }

    /// MEM-FR-HDVS.
    pub fn note_turn(&self, episode: Episode) -> MemoryResult<()> {
        if !self.is_on() {
            return Ok(());
        }
        // MEM-FR-ZSLS: also a comment can hold a credential, and later discussions
        // read this record.
        if [&episode.request, &episode.answer].iter().any(|text| text::looks_like_credential(text))
        {
            return Ok(());
        }
        let request = episode.request.trim().chars().take(REQUEST_CHARS).collect();
        let episode = Episode { request, at: self.now(), ..episode };
        self.store(Scope::Project)?
            .add_episode(&self.owner, &episode, KEPT_EPISODES)
            .map_err(failed)
    }

    /// MEM-FR-LWOS.
    pub fn forget_discussion(&self, discussion_id: &str) -> MemoryResult<()> {
        match self.is_on() {
            true => self
                .store(Scope::Project)?
                .erase_episodes(&self.owner, Some(discussion_id))
                .map_err(failed),
            false => Ok(()),
        }
    }

    /// MEM-FR-EJJB, MEM-FR-HHZI, MEM-FR-MCQZ: review one discussion. Answers
    /// with the count of applied changes, or `None` where no review ran.
    pub fn review(
        &self,
        discussion_id: &str,
        comments: &[ReviewComment],
    ) -> MemoryResult<Option<usize>> {
        self.review_marked(discussion_id, None, comments)
    }

    /// MEM-FR-DYDB: review the comments of one topic of a discussion, one time in
    /// one day.
    pub fn review_topic(
        &self,
        discussion_id: &str,
        topic_id: &str,
        comments: &[ReviewComment],
    ) -> MemoryResult<Option<usize>> {
        self.review_marked(discussion_id, Some(topic_id), comments)
    }

    fn review_marked(
        &self,
        discussion_id: &str,
        topic_id: Option<&str>,
        comments: &[ReviewComment],
    ) -> MemoryResult<Option<usize>> {
        let Some(parts) = &self.adapters else { return Ok(None) };
        let Some(reviewer) = &parts.reviewer else { return Ok(None) };
        let own = comments.iter().rev().find(|c| c.by_author);
        let Some(last) = own.map(|c| c.at.clone()) else { return Ok(None) };
        let project = self.store(Scope::Project)?;
        // The mark of a discussion is its last comment of the author that was
        // read, and the mark of a topic is the instant of its review.
        let (key, mark) = match topic_id {
            Some(topic_id) => (format!("topic:{topic_id}"), self.now()),
            None => (discussion_id.to_string(), last.clone()),
        };
        let read = project.review_mark(&self.owner, &key).map_err(failed)?;
        let same_day = |read: &str| topic_id.is_some() && read.get(..10) == mark.get(..10);
        if read.is_some_and(|read| read >= last || same_day(&read)) {
            return Ok(None);
        }
        // Before the call, so a failure is not repeated.
        project.set_review_mark(&self.owner, &key, &mark).map_err(failed)?;
        let said: Vec<&str> = comments.iter().map(|c| c.text.as_str()).collect();
        let mut related = Vec::new();
        for scope in [Scope::Author, Scope::Project] {
            let Ok(store) = self.store(scope) else { continue };
            self.tidy(store);
            let found =
                store.search(&self.owner, &said.join("\n"), MAX_REVIEW_RELATED / 2, Match::Any);
            related.extend(found.map_err(failed)?);
        }
        let changes = reviewer.review(comments, &related).map_err(failed)?;
        let writer = Writer {
            cause: Cause::Review,
            ..Writer::turn(None, Some(discussion_id.to_string()), true)
        };
        let mut applied = 0;
        for Reviewed { change, author_words } in changes {
            if applied == MAX_REVIEW_CHANGES {
                break;
            }
            // An agent can repeat the text of a document, and only the author
            // decides what is remembered.
            let mut own = comments.iter().filter(|c| c.by_author);
            if !own.any(|c| text::quotes(&c.text, &author_words)) {
                continue;
            }
            let done = match change {
                ReviewChange::Add { scope, draft, replaces } => {
                    let result = self.remember(scope, draft, &replaces, &[], &writer);
                    matches!(result, Ok(Remembered::Added(_)))
                }
                ReviewChange::Revise { id, title, body } => self
                    .revise(&id, Revision { title, body, ..Revision::default() }, &writer)
                    .is_ok(),
                ReviewChange::Retire { id } => {
                    self.retire(&id, RetireReason::Outdated, &writer).is_ok()
                }
            };
            applied += usize::from(done);
        }
        Ok(Some(applied))
    }
}
