//! The parts in which a long conversation is served (CMS-FR-YEQF, CTL-FR-TXES).
//! The log is always read whole; what leaves the backend is a part of it.

use std::borrow::Cow;

use serde::Serialize;

use crate::comments::{Comment, Discussion};

/// CMS-FR-YEQF: how many comments of the Dashboard conversation an answer holds.
pub const NEWEST: usize = 100;
/// CTL-FR-TXES.
pub const MAX_LIMIT: usize = 200;

pub const ERR_UNKNOWN_DISCUSSION: &str = "unknown_discussion";
pub const ERR_UNKNOWN_COMMENT: &str = "unknown_comment";

/// The discussion with these comments, and no other.
fn holding(discussion: &Discussion, comments: Vec<Comment>) -> Discussion {
    Discussion {
        id: discussion.id.clone(),
        target: discussion.target.clone(),
        fragment_target: discussion.fragment_target.clone(),
        comments,
        resolved: discussion.resolved,
        created_at: discussion.created_at.clone(),
        updated_at: discussion.updated_at.clone(),
        map_node: discussion.map_node.clone(),
        earlier_comments: discussion.earlier_comments,
        resolution: discussion.resolution.clone(),
    }
}

/// CMS-FR-YEQF: a discussion as an answer or an event carries it. One of the
/// surface `floor` holds its newest 100 comments and the count of the earlier
/// ones, and each other one is whole.
pub fn part_of(discussion: &Discussion) -> Cow<'_, Discussion> {
    if !discussion.is_floor() || discussion.earlier_comments.is_some() {
        return Cow::Borrowed(discussion);
    }
    let earlier = discussion.comments.len().saturating_sub(NEWEST);
    Cow::Owned(Discussion {
        earlier_comments: Some(earlier),
        ..holding(discussion, discussion.comments[earlier..].to_vec())
    })
}

/// [`part_of`] for the answer of a command.
pub fn served(discussion: Discussion) -> Discussion {
    match part_of(&discussion) {
        Cow::Owned(part) => part,
        Cow::Borrowed(_) => discussion,
    }
}

/// CTL contract surface: the answer of `read_discussion_page`.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscussionPage {
    /// The discussion with no comments: `comments` is the page.
    pub discussion: Discussion,
    pub comments: Vec<Comment>,
    pub earlier: usize,
    pub later: usize,
}

/// CTL-FR-TXES: at most `limit` comments before one comment, near one comment, or
/// the newest ones.
pub fn page(
    discussion: &Discussion,
    before: Option<&str>,
    around: Option<&str>,
    limit: usize,
) -> Result<DiscussionPage, String> {
    let all = &discussion.comments;
    let limit = limit.clamp(1, MAX_LIMIT);
    let at = |id: &str| {
        all.iter().position(|c| c.id == id).ok_or_else(|| ERR_UNKNOWN_COMMENT.to_string())
    };
    let end = match (before, around) {
        (Some(before), _) => at(before)?,
        // The comment stands in the middle, and a page near an end is full.
        (None, Some(around)) => (at(around)? + limit.div_ceil(2)).max(limit).min(all.len()),
        (None, None) => all.len(),
    };
    let start = end.saturating_sub(limit);
    Ok(DiscussionPage {
        discussion: holding(discussion, Vec::new()),
        comments: all[start..end].to_vec(),
        earlier: start,
        later: all.len() - end,
    })
}
