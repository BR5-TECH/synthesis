//! DRM-FR-YPGU to DRM-FR-KAYU: what the agent did not go over yet.

use std::collections::{HashMap, HashSet};

use super::super::*;
use crate::actors::Actor;
use crate::agent_memory::core::SimilarImport;
use crate::agent_memory::model::{MemoryEntry, MemoryError};
use crate::agent_memory::AgentMemory;
use crate::conversation::{decisions, labels, topics, work};
use crate::factory::maintainer::model::{ActionCause, MaintainerAction};

/// DRM-FR-YPGU, DRM-FR-KSBI.
pub(super) const QUIET_HOURS: i64 = 24;
const OLDEST_DAYS: i64 = 30;
const MAX_PIECES: usize = 20;
const MAX_CHARS: usize = 60_000;
/// One long talk leaves room for the others.
const PIECE_CHARS: usize = 15_000;

/// The mark of the decisions, and the one of the results of actions.
const DECISIONS: &str = "decisions";
const RESULTS: &str = "results";
/// The mark of the records of large work.
const WORK: &str = "work";

/// LWK-FR-GFKW.
const WORK_FROM_UNREAD: usize = 3;
const WORK_COMPARED: usize = 20;
const ASKED_CHARS: usize = 200;

/// One piece of material.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Piece {
    /// DRM-FR-KAYU: the mark that is set when the piece was read.
    pub key: String,
    pub mark: String,
    /// The instant that sorts it.
    pub at: String,
    /// What it is, for the agent.
    pub about: String,
    pub text: String,
    /// DRM-FR-UEQG: whether a part of it waits for the next dream.
    pub more: bool,
}

#[derive(Debug, Default)]
pub(super) struct Material {
    pub pieces: Vec<Piece>,
    /// DRM-FR-UEQG: whether a part was left over.
    pub more: bool,
}

impl Material {
    pub(super) fn is_empty(&self) -> bool {
        self.pieces.is_empty()
    }

    pub(super) fn marks(&self) -> Vec<(String, String)> {
        self.pieces.iter().map(|p| (p.key.clone(), p.mark.clone())).collect()
    }
}

/// DRM-FR-KSBI: the oldest pieces that fit. The first one always goes, so one long
/// piece never stops the rest.
fn chosen(mut pieces: Vec<Piece>) -> Material {
    pieces.sort_by(|a, b| a.at.cmp(&b.at));
    let count = pieces.len();
    let mut left = MAX_CHARS;
    let fits = |piece: &Piece| {
        let size = piece.text.chars().count();
        let fits = size <= left || left == MAX_CHARS;
        left = left.saturating_sub(size);
        fits
    };
    let pieces: Vec<Piece> = pieces.into_iter().take(MAX_PIECES).take_while(fits).collect();
    let more = pieces.len() < count || pieces.iter().any(|piece| piece.more);
    Material { more, pieces }
}

fn hours_ago(hours: i64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64);
    crate::notes::format_rfc3339_utc(now - hours * 60 * 60)
}

/// DRM-FR-LDDW: the comments alone. Where they are too long, the newest stay.
fn text_of(said: &[&comments::Comment]) -> String {
    let line = |c: &comments::Comment| {
        let writer = match &c.author {
            Participant::Agent { handle, .. } => format!("{handle} (an agent)"),
            // DRM-FR-MIRN.
            human => format!("{} (the author)", handle_of(human)),
        };
        format!("[{}] {writer}:\n{}", c.created_at, comments::visible_body(&c.body).trim())
    };
    let mut left = PIECE_CHARS;
    let mut lines = Vec::new();
    for comment in said.iter().rev() {
        let mut text = line(comment);
        let size = text.chars().count();
        if size > left && !lines.is_empty() {
            lines.push("[Earlier comments are left out.]".to_string());
            break;
        }
        if size > left {
            text = text.chars().take(left).collect();
        }
        left = left.saturating_sub(size);
        lines.push(text);
    }
    lines.reverse();
    lines.join("\n\n")
}

fn by_author(said: &[&comments::Comment]) -> bool {
    said.iter().any(|c| matches!(c.author, Participant::Human { .. }))
}

/// DRM-FR-ZHFK: whether this was said after the erase of what the talk had taught.
fn is_after(at: &str, erased: &Option<String>) -> bool {
    erased.as_deref().is_none_or(|erased| at > erased)
}

/// The unread topics.
fn of_topics(
    roots: &OwnedRoots,
    memory: &AgentMemory,
    quiet_hours: i64,
    out: &mut Vec<Piece>,
) -> Result<(), MemoryError> {
    let (oldest, quiet) = (hours_ago(24 * OLDEST_DAYS), hours_ago(quiet_hours));
    let mut read: HashMap<String, Option<Discussion>> = HashMap::new();
    for topic in topics::read(&roots.store) {
        let key = format!("topic:{}", topic.id);
        if topic.last_at < oldest || memory.read_mark(&key)?.is_some_and(|m| m >= topic.last_at) {
            continue;
        }
        let discussion = read
            .entry(topic.discussion_id.clone())
            .or_insert_with(|| topics::discussion_of(roots.borrowed(), &topic));
        let Some(discussion) = discussion else { continue };
        if topic.is_open() && topic.last_at > quiet && !discussion.resolved {
            continue;
        }
        let mut said = labels::comments_of(discussion, &topic.id);
        let erased = memory.erased_at(&[&topic.discussion_id])?;
        said.retain(|c| is_after(&c.created_at, &erased));
        if !by_author(&said) {
            continue;
        }
        let state = match &topic.outcome {
            Some(outcome) => format!("{}: {outcome}", topic.state.as_str()),
            None => topic.state.as_str().to_string(),
        };
        // DRM-FR-ZHFK: the title and the outcome can tell what was erased.
        let about = match erased {
            Some(_) => format!("a topic of the discussion {}", topic.discussion_id),
            None => format!(
                "the topic \"{}\" of the discussion {} ({state})",
                topic.title, topic.discussion_id
            ),
        };
        out.push(Piece {
            mark: topic.last_at.clone(),
            at: topic.last_at.clone(),
            about,
            text: text_of(&said),
            more: false,
            key,
        });
    }
    Ok(())
}

/// The unread discussions in which the agent answered outside each topic.
fn of_discussions(
    roots: &OwnedRoots,
    memory: &AgentMemory,
    quiet_hours: i64,
    out: &mut Vec<Piece>,
) -> Result<(), MemoryError> {
    let (oldest, quiet) = (hours_ago(24 * OLDEST_DAYS), hours_ago(quiet_hours));
    let mut seen = HashSet::new();
    for episode in memory.episodes()? {
        if episode.at < oldest {
            break;
        }
        // The newest episode of the discussion comes first.
        if episode.topic_id.is_some() || !seen.insert(episode.discussion_id.clone()) {
            continue;
        }
        let key = episode.discussion_id;
        let mark = memory.read_mark(&key)?;
        if mark.as_ref().is_some_and(|mark| *mark >= episode.at) {
            continue;
        }
        let found = comments::read_discussion_by_id(&roots.store, &roots.worktree, &key);
        let Some(discussion) = found else { continue };
        let erased = memory.erased_at(&[&key])?;
        let said: Vec<&comments::Comment> = discussion
            .comments
            .iter()
            .filter(|c| labels::topic_of(&discussion, &c.id).is_none())
            .filter(|c| is_after(&c.created_at, &erased))
            .collect();
        let Some(last) = said.last().map(|c| c.created_at.clone()) else { continue };
        let ready = discussion.resolved || last <= quiet;
        if !ready || !by_author(&said) || mark.is_some_and(|mark| mark >= last) {
            continue;
        }
        out.push(Piece {
            // The episode of an answer is a moment younger than its comment.
            mark: last.clone().max(episode.at),
            at: last,
            about: format!("the discussion {key} about {}", episode.subject),
            text: text_of(&said),
            more: false,
            key,
        });
    }
    Ok(())
}

/// The lines of one list of short things, the oldest first. `None` where it is empty.
fn piece_of_lines(key: &str, about: &str, lines: Vec<(String, String, String)>) -> Option<Piece> {
    let mut left = PIECE_CHARS;
    let mut text = Vec::new();
    let mut end = None;
    let mut more = false;
    for (mark, at, line) in lines {
        let size = line.chars().count();
        if size > left && end.is_some() {
            more = true;
            break;
        }
        left = left.saturating_sub(size);
        text.push(line);
        end = Some((mark, at));
    }
    let (mark, at) = end?;
    let (key, about) = (key.to_string(), about.to_string());
    Some(Piece { key, mark, at, about, text: text.join("\n"), more })
}

/// The decisions after the last one that was read.
fn of_decisions(
    roots: &OwnedRoots,
    memory: &AgentMemory,
    present: Option<Actor>,
) -> Result<Option<Piece>, MemoryError> {
    let all = decisions::read(&roots.store);
    let read = memory.read_mark(DECISIONS)?;
    let from = read.and_then(|id| all.iter().position(|d| d.id == id)).map_or(0, |at| at + 1);
    let oldest = hours_ago(24 * OLDEST_DAYS);
    let line = |d: &decisions::DecisionEntry| {
        let place = d.discussion_id.as_ref().map(|id| format!(" (discussion {id})"));
        let outcome = serde_json::to_value(d.outcome).unwrap_or_default();
        // DRM-FR-MIRN.
        let by = d.by.clone().map(|by| by.shown_as(present.as_ref()).name);
        // DRM-FR-NJGD.
        let reason = d.reason_line().map(|why| format!(". The author said why: \"{why}\""));
        format!(
            "- decision {}, by {}, {}, {}, about {}: {}{}{}",
            d.id,
            by.as_deref().unwrap_or("a person who is not recorded"),
            d.at,
            outcome.as_str().unwrap_or_default(),
            d.subject.name,
            d.words,
            place.unwrap_or_default(),
            reason.unwrap_or_default(),
        )
    };
    let mut lines = Vec::new();
    for d in all[from..].iter().filter(|d| d.at >= oldest) {
        let mut places = vec![d.id.as_str()];
        places.extend(d.discussion_id.as_deref());
        if is_after(&d.at, &memory.erased_at(&places)?) {
            lines.push((d.id.clone(), d.at.clone(), line(d)));
        }
    }
    Ok(piece_of_lines(DECISIONS, "what the author decided with a click or in words", lines))
}

/// DRM-FR-XQGS: what an import added beside entries that say nearly the same.
fn of_imports(memory: &AgentMemory) -> Result<Vec<Piece>, MemoryError> {
    let named = |e: &MemoryEntry| format!("[{}] {}: {}", e.id, e.title, e.body);
    let piece = |import: SimilarImport| {
        let line = |(entry, near): &(MemoryEntry, Vec<MemoryEntry>)| {
            let near = near.iter().map(|e| format!("\n  similar: {}", named(e)));
            format!("- imported {}{}", named(entry), near.collect::<String>())
        };
        Piece {
            key: format!("import:{}", import.import_id),
            mark: import.at.clone(),
            at: import.at,
            about: "entries that the author imported, and what they are similar to".into(),
            text: import.pairs.iter().map(line).collect::<Vec<_>>().join("\n"),
            more: false,
        }
    };
    Ok(memory.similar_imports()?.into_iter().map(piece).collect())
}

/// MNT-FR-GIMW: the actions of the agent that have a result, in the order of the
/// results.
pub(super) fn results<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Vec<MaintainerAction> {
    let Ok(home) = crate::factory::orchestrator::store::home(app) else { return Vec::new() };
    let file = crate::factory::maintainer::load(&home).unwrap_or_default();
    let own = |a: &MaintainerAction| a.result.is_some() && a.cause != ActionCause::External;
    let mut actions: Vec<MaintainerAction> = file.actions.into_iter().filter(own).collect();
    actions.sort_by(|a, b| {
        let at = |a: &MaintainerAction| a.result.as_ref().map(|r| r.at.clone());
        at(a).cmp(&at(b))
    });
    actions
}

fn of_results<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    memory: &AgentMemory,
) -> Result<Option<Piece>, MemoryError> {
    let read = memory.read_mark(RESULTS)?.unwrap_or_else(|| hours_ago(24 * OLDEST_DAYS));
    let line = |action: MaintainerAction| {
        let at = action.result.as_ref().map(|r| r.at.clone()).filter(|at| *at > read)?;
        let seen = crate::factory::maintainer::results::observation(&action)?;
        let line = format!("- outcome {}, {at}: {}. {}", action.id, seen.title, seen.body);
        Some((at.clone(), at, line))
    };
    let lines = results(app).into_iter().filter_map(line).collect();
    Ok(piece_of_lines(RESULTS, "how the work went on after your own actions", lines))
}

/// LWK-FR-GFKW: the newest lines that fit in one piece, so that its mark is always the
/// last record.
fn newest(mut lines: Vec<(String, String, String)>) -> Vec<(String, String, String)> {
    let mut left = PIECE_CHARS;
    let fits = |(_, _, line): &&(String, String, String)| {
        let size = line.chars().count();
        let fits = size <= left;
        left = left.saturating_sub(size);
        fits
    };
    let count = lines.iter().rev().take(WORK_COMPARED).take_while(fits).count();
    lines.split_off(lines.len() - count)
}

/// LWK-FR-GFKW: the newest records of large work, read or not, so that they can be
/// compared.
fn of_work(roots: &OwnedRoots, memory: &AgentMemory) -> Result<Option<Piece>, MemoryError> {
    let all = work::work_records(&roots.store);
    let read = memory.read_mark(WORK)?;
    let from = read.and_then(|id| all.iter().position(|w| w.id == id)).map_or(0, |at| at + 1);
    let oldest = hours_ago(24 * OLDEST_DAYS);
    let mut discussions: HashMap<&str, Option<Discussion>> = HashMap::new();
    let mut lines = Vec::new();
    let mut unread = 0;
    for (at, record) in all.iter().enumerate().filter(|(_, record)| record.at >= oldest) {
        let id = record.discussion_id.as_str();
        let discussion = discussions
            .entry(id)
            .or_insert_with(|| comments::read_discussion_by_id(&roots.store, &roots.worktree, id));
        let asked = discussion.iter().flat_map(|d| &d.comments).find(|c| c.id == record.comment_id);
        let Some(asked) = asked else { continue };
        if !is_after(&asked.created_at, &memory.erased_at(&[id])?) {
            continue;
        }
        unread += usize::from(at >= from);
        let text = comments::one_line(&comments::visible_body(&asked.body), ASKED_CHARS);
        lines.push((record.id.clone(), record.at.clone(), work::line_of(record, &text)));
    }
    if unread < WORK_FROM_UNREAD {
        return Ok(None);
    }
    Ok(piece_of_lines(WORK, "how your large pieces of work went, divided and alone", newest(lines)))
}

/// DRM-FR-YPGU, DRM-FR-KSBI. A topic or a discussion that had no comment for
/// `quiet_hours` is at rest (DRM-FR-SUQD).
pub(super) fn unread<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    roots: &OwnedRoots,
    memory: &AgentMemory,
    quiet_hours: i64,
) -> Result<Material, MemoryError> {
    let mut pieces = Vec::new();
    of_topics(roots, memory, quiet_hours, &mut pieces)?;
    of_discussions(roots, memory, quiet_hours, &mut pieces)?;
    pieces.extend(of_decisions(roots, memory, crate::actors::present_person(app))?);
    pieces.extend(of_imports(memory)?);
    pieces.extend(of_results(app, memory)?);
    pieces.extend(of_work(roots, memory)?);
    Ok(chosen(pieces))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(at: usize, size: usize) -> Piece {
        Piece {
            key: format!("k{at}"),
            mark: "m".into(),
            at: format!("{at:03}"),
            about: String::new(),
            text: "x".repeat(size),
            more: false,
        }
    }

    // DRM-FR-KSBI, DRM-FR-UEQG.
    #[test]
    fn a_dream_gets_the_oldest_pieces_that_fit_and_the_rest_waits() {
        for (name, pieces, count, more) in [
            ("nothing", vec![], 0, false),
            ("all fit", vec![piece(2, 10), piece(1, 10)], 2, false),
            ("too many", (0..25).map(|i| piece(i, 1)).collect(), 20, true),
            ("too long", (0..5).map(|i| piece(i, 25_000)).collect(), 2, true),
            ("one long piece goes", vec![piece(1, 70_000), piece(2, 1)], 1, true),
        ] {
            let material = chosen(pieces);
            assert_eq!((material.pieces.len(), material.more), (count, more), "{name}");
            assert!(material.pieces.is_sorted_by_key(|p| p.at.clone()), "{name}");
        }
    }

    // DRM-FR-KSBI, DRM-FR-KAYU, DRM-FR-UEQG.
    #[test]
    fn a_long_list_gives_its_oldest_lines_and_says_that_the_rest_waits() {
        for (name, sizes, mark, more) in [
            ("all fit", vec![10, 10], "m1", false),
            ("the last one waits", vec![8_000, 6_000, 6_000], "m1", true),
            ("one long line goes", vec![20_000, 1], "m0", true),
        ] {
            let line = |(at, size): (usize, usize)| {
                (format!("m{at}"), format!("{at:03}"), "x".repeat(size))
            };
            let lines = sizes.into_iter().enumerate().map(line).collect();
            let piece = piece_of_lines(DECISIONS, "decisions", lines).unwrap();
            assert_eq!((piece.mark.as_str(), piece.more), (mark, more), "{name}");
            assert_eq!(chosen(vec![piece]).more, more, "{name}");
        }
        assert!(piece_of_lines(DECISIONS, "decisions", Vec::new()).is_none());
    }

    // LWK-FR-GFKW
    #[test]
    fn the_newest_records_of_large_work_go_together() {
        for (name, sizes, first, count) in [
            ("all fit", vec![10; 3], "m0", 3),
            ("more than twenty", vec![10; 25], "m5", 20),
            ("too long together", vec![8_000, 6_000, 6_000], "m1", 2),
        ] {
            let line = |(at, size): (usize, usize)| {
                (format!("m{at}"), format!("{at:03}"), "x".repeat(size))
            };
            let given = newest(sizes.into_iter().enumerate().map(line).collect());
            assert_eq!((given[0].0.as_str(), given.len()), (first, count), "{name}");
        }
    }
}
