//! The `factory` owner: one discussion target for each Factory surface of the
//! project (CMS-FR-RPSZ, CMS-FR-JDDO; `FDS-factory-discussions.md`
//! FDS-FR-WLNJ, FDS-FR-CNWP, FDS-FR-ZAOO, FDS-FR-GVRK).
//!
//! Each target has its own log in the repository machine store:
//! `comments/factory/<surface>/<key>.jsonl`. The key is `none` for a target
//! with no subject, and `s` with the hexadecimal UTF-8 bytes of the subject
//! for a target with one. So the key is safe as a file name, and the target is
//! read back from the file name alone. The attachments and the question sets of
//! all Factory threads sit in `comments/factory/`.

use super::*;

/// The folder of the Factory owner under the comments root.
pub(super) const FACTORY_SUBDIR: &str = "factory";

/// The key of the log of a target with no subject.
const NO_SUBJECT_KEY: &str = "none";

/// FDS-FR-WLNJ, CMS-FR-RPSZ: a target whose subject does not match its surface.
pub const ERR_INVALID_FACTORY_TARGET: &str = "invalid_factory_target";

/// The longest subject that a target can hold. A plan item id or a run id is
/// much shorter.
const MAX_SUBJECT_CHARS: usize = 200;

/// FDS-FR-WLNJ: the surface of a `factory` target.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FactorySurface {
    Floor,
    Roadmap,
    Feature,
    #[serde(rename = "change_request")]
    ChangeRequest,
    Batch,
    Run,
    Failure,
    Merge,
    Reconcile,
    /// One request from outside (`FIN-factory-intake.md`).
    Intake,
}

impl FactorySurface {
    pub const ALL: [FactorySurface; 10] = [
        Self::Floor,
        Self::Roadmap,
        Self::Feature,
        Self::ChangeRequest,
        Self::Batch,
        Self::Run,
        Self::Failure,
        Self::Merge,
        Self::Reconcile,
        Self::Intake,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Floor => "floor",
            Self::Roadmap => "roadmap",
            Self::Feature => "feature",
            Self::ChangeRequest => "change_request",
            Self::Batch => "batch",
            Self::Run => "run",
            Self::Failure => "failure",
            Self::Merge => "merge",
            Self::Reconcile => "reconcile",
            Self::Intake => "intake",
        }
    }

    /// The surface of its wire name.
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.as_str() == text)
    }

    /// FDS-FR-WLNJ: the surfaces whose subject is null. A project has one
    /// roadmap discussion.
    pub fn has_no_subject(self) -> bool {
        matches!(self, Self::Floor | Self::Roadmap | Self::Batch | Self::Reconcile)
    }
}

/// FDS-FR-LRPH: the role slot that answers a Factory surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FactorySlot {
    Floor,
    Planning,
    Reconcile,
}

impl FactorySlot {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Floor => "floor",
            Self::Planning => "planning",
            Self::Reconcile => "reconcile",
        }
    }
}

impl FactorySurface {
    /// FDS-FR-LRPH: the role slot of the surface.
    pub fn slot(self) -> FactorySlot {
        match self {
            Self::Floor | Self::Batch | Self::Run | Self::Failure | Self::Merge => {
                FactorySlot::Floor
            }
            Self::Roadmap | Self::Feature | Self::ChangeRequest | Self::Intake => {
                FactorySlot::Planning
            }
            Self::Reconcile => FactorySlot::Reconcile,
        }
    }
}

/// FDS contract surface `FactorySelection` (FDS-FR-ZAOO). A field that the
/// shape does not hold is refused (CMS-FR-JDDO).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FactorySelection {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_id: Option<String>,
    /// An unpublished change request of the feature of the surface.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(rename = "draftId")]
    pub draft_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feature_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub story: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scenario: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finding_id: Option<String>,
}

impl FactorySelection {
    /// A selection with no field set records nothing.
    pub fn is_empty(&self) -> bool {
        *self == FactorySelection::default()
    }
}

/// CMS-FR-JDDO: the selection of a comment input. A value that is not a
/// `FactorySelection` is `malformed_attachment`, and a selection on an owner
/// that is not `factory` is refused in the same way.
pub fn parse_selection(
    target: &DiscussionTarget,
    value: Option<serde_json::Value>,
) -> Result<Option<FactorySelection>, String> {
    let Some(value) = value.filter(|v| !v.is_null()) else { return Ok(None) };
    if !matches!(target, DiscussionTarget::Factory { .. }) {
        return Err(ERR_MALFORMED_ATTACHMENT.to_string());
    }
    let selection: FactorySelection =
        serde_json::from_value(value).map_err(|_| ERR_MALFORMED_ATTACHMENT.to_string())?;
    Ok((!selection.is_empty()).then_some(selection))
}

/// FDS-FR-WLNJ: the subject is null for `floor`, `roadmap`, `batch`, and
/// `reconcile`, and a non-blank id for each other surface.
pub fn validate_factory_target(target: &DiscussionTarget) -> Result<(), String> {
    let DiscussionTarget::Factory { surface, subject } = target else { return Ok(()) };
    let subject = subject.as_deref();
    let valid = if surface.has_no_subject() {
        subject.is_none()
    } else {
        subject.is_some_and(|s| {
            !s.trim().is_empty() && s.chars().count() <= MAX_SUBJECT_CHARS && s.trim() == s
        })
    };
    if valid {
        Ok(())
    } else {
        Err(ERR_INVALID_FACTORY_TARGET.to_string())
    }
}

/// The key of the log of one subject.
fn subject_key(subject: Option<&str>) -> String {
    match subject {
        None => NO_SUBJECT_KEY.to_string(),
        Some(s) => {
            let hex: String = s.bytes().map(|b| format!("{b:02x}")).collect();
            format!("s{hex}")
        }
    }
}

/// The subject of a log key, or `None` where the key is not one that
/// [`subject_key`] makes.
fn subject_of_key(key: &str) -> Option<Option<String>> {
    if key == NO_SUBJECT_KEY {
        return Some(None);
    }
    let hex = key.strip_prefix('s')?.as_bytes();
    // Only the lowercase hexadecimal that `subject_key` writes is a key, so a
    // stray file name gives no target and no second key of one subject.
    if hex.is_empty()
        || hex.len() % 2 != 0
        || !hex.iter().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    {
        return None;
    }
    let digit = |b: u8| if b <= b'9' { b - b'0' } else { b - b'a' + 10 };
    let bytes: Vec<u8> = hex.chunks(2).map(|pair| digit(pair[0]) * 16 + digit(pair[1])).collect();
    String::from_utf8(bytes).ok().map(Some)
}

/// FDS-FR-GVRK: the folder of the Factory owner, `comments/factory/`, behind
/// the FSA-FR-10 escape gate. It holds the attachments and the question sets
/// of every Factory thread.
pub(super) fn factory_comments_dir(root: &crate::fs::RootFs) -> Result<PathBuf, String> {
    fsa::resolve_under(root, format!("{COMMENTS_REL}/{FACTORY_SUBDIR}")).map_err(|e| e.to_string())
}

/// The log of one Factory target.
pub(super) fn factory_log_path(
    root: &crate::fs::RootFs,
    surface: FactorySurface,
    subject: Option<&str>,
) -> Result<PathBuf, String> {
    fsa::resolve_under(
        factory_comments_dir(root)?,
        format!("{}/{}.jsonl", surface.as_str(), subject_key(subject)),
    )
    .map_err(|e| e.to_string())
}

/// FDS-FR-CNWP: every discussion of one Factory target, resolved ones
/// included, in the order they were opened.
pub fn fold_factory_discussions(
    root: &crate::fs::RootFs,
    surface: FactorySurface,
    subject: Option<&str>,
) -> Vec<Discussion> {
    let Ok(path) = factory_log_path(root, surface, subject) else { return Vec::new() };
    let Ok(text) = root.read_text(&path) else {
        // No log yet is no discussion; the first append creates it.
        return Vec::new();
    };
    log_cache::folded(&path, &text, |events| {
        fold_events_for(FoldTarget::FactoryDiscussion { surface, subject }, events)
    })
}

/// CMS-FR-32: each Factory target that the store holds a log for.
pub fn stored_factory_targets(root: &crate::fs::RootFs) -> Vec<DiscussionTarget> {
    let Ok(dir) = factory_comments_dir(root) else { return Vec::new() };
    let mut out = Vec::new();
    for surface in FactorySurface::ALL {
        let Ok(sub) = fsa::resolve_under(&dir, surface.as_str()) else { continue };
        let Ok(entries) = root.list_dir(&sub) else { continue };
        let mut keys: Vec<String> = entries
            .into_iter()
            .filter_map(|e| e.name.strip_suffix(".jsonl").map(str::to_string))
            .collect();
        keys.sort();
        for key in keys {
            if let Some(subject) = subject_of_key(&key) {
                out.push(DiscussionTarget::Factory { surface, subject });
            }
        }
    }
    out
}

/// FDS-FR-CNWP: the most recent unresolved discussion of the target, or
/// `None`. It creates nothing.
pub fn find_open_factory_discussion(
    root: &crate::fs::RootFs,
    surface: FactorySurface,
    subject: Option<&str>,
) -> Option<Discussion> {
    let all = fold_factory_discussions(root, surface, subject);
    newest_unresolved(&all).cloned()
}

/// FDS-FR-CNWP: the most recent of the discussions that are not resolved.
pub fn newest_unresolved(all: &[Discussion]) -> Option<&Discussion> {
    all.iter()
        .filter(|d| !d.resolved)
        .max_by(|a, b| a.updated_at.cmp(&b.updated_at).then_with(|| a.id.cmp(&b.id)))
}

/// Serializes the opening step of a Factory thread, so two opens of one
/// target that arrive together give one thread.
static FACTORY_OPEN_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// FDS-FR-CNWP: the most recent unresolved discussion of the target. Where
/// the target has none, one append opens a discussion with no fragment
/// target and with `opening` as its first comment, because a discussion is
/// never created empty (CMS-FR-14). Answers the discussion and whether it is
/// new.
pub fn open_factory_discussion_in(
    root: &crate::fs::RootFs,
    target: &DiscussionTarget,
    opening: &str,
    stamp: Stamp<'_>,
) -> Result<(Discussion, bool), String> {
    validate_factory_target(target)?;
    let DiscussionTarget::Factory { surface, subject } = target else {
        return Err(ERR_INVALID_FACTORY_TARGET.to_string());
    };
    // The lock guards no in-memory state, so a lock that a panic poisoned is
    // safe to take again.
    let _guard = FACTORY_OPEN_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(found) = find_open_factory_discussion(root, *surface, subject.as_deref()) {
        return Ok((found, false));
    }
    let opened = open_factory_thread_in(
        root,
        target,
        Opening { body: opening.to_string(), attachments: Vec::new(), spoken_original: None },
        None,
        stamp,
    )?;
    Ok((opened.0, true))
}

/// CMS-FR-57, CMS-FR-JDDO: a new discussion of a Factory target, with its
/// first comment and the selection of that comment, in one append. Answers
/// the discussion and the id of the comment.
pub fn open_factory_thread_in(
    root: &crate::fs::RootFs,
    target: &DiscussionTarget,
    opening: Opening,
    selection: Option<FactorySelection>,
    stamp: Stamp<'_>,
) -> Result<(Discussion, String), String> {
    validate_factory_target(target)?;
    let Opening { body, attachments, spoken_original } = opening;
    if body.trim().is_empty() {
        return Err(ERR_EMPTY_BODY.to_string());
    }
    // FDS-FR-ZIGT: a project has one Dashboard conversation, so a comment that
    // would open another one goes into it.
    let current = target
        .is_floor()
        .then(|| find_open_factory_discussion(root, FactorySurface::Floor, None))
        .flatten();
    if let Some(current) = current {
        let parts = CommentParts { body, quotes: Vec::new(), attachments, spoken_original };
        return add_comment_with_selection(
            root,
            current.log_ref(),
            &current.id,
            parts,
            selection,
            stamp,
        );
    }
    let log = log_ref_for(target, None);
    let stored = store_attachments(root, log.scope, attachments)?;
    let discussion_id = new_note_id();
    let comment_id = new_note_id();
    let mut bodies = vec![
        (
            discussion_id.clone(),
            EventBody::DiscussionOpened {
                target: Some(target.clone()),
                draft_id: None,
                fragment_target: None,
                map_node: None,
            },
        ),
        (
            discussion_id.clone(),
            EventBody::CommentAdded {
                comment_id: comment_id.clone(),
                body,
                quotes: Vec::new(),
                attachments: stored,
                option_descriptions: Vec::new(),
                spoken_original: spoken_original.filter(|t| !t.trim().is_empty()),
                tool_calls: Vec::new(),
                topic_id: None,
                facts: Default::default(),
            },
        ),
    ];
    if let Some(selection) = selection {
        bodies.push((
            discussion_id.clone(),
            EventBody::SelectionRecorded { comment_id: comment_id.clone(), selection },
        ));
    }
    append_as_scoped(root, log.scope, log.file_rel, stamp.by, stamp.at, bodies)?;
    Ok((log.find(root, &discussion_id)?, comment_id))
}

/// CMS-FR-JDDO: the selection event of a comment that was just appended. It
/// goes into the log of the comment, beside it.
pub fn selection_event(
    thread_id: &str,
    comment_id: &str,
    selection: FactorySelection,
) -> (String, EventBody) {
    (
        thread_id.to_string(),
        EventBody::SelectionRecorded { comment_id: comment_id.to_string(), selection },
    )
}
