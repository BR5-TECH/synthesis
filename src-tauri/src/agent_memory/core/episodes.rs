//! The episodes of an agent (MEM-FR-HDVS to MEM-FR-LWOS).

use super::*;

/// MEM-FR-BMYZ, MEM-FR-HDVS.
const RECENT: usize = 8;
const RECENT_OF_ONE: usize = 2;
const RECENT_OF_MAIN: usize = 4;
const REQUEST_CHARS: usize = 300;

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

    /// Each kept episode, the newest first.
    pub fn episodes(&self) -> MemoryResult<Vec<Episode>> {
        if !self.is_on() {
            return Ok(Vec::new());
        }
        self.store(Scope::Project)?.recent_episodes(&self.owner, KEPT_EPISODES).map_err(failed)
    }
}
