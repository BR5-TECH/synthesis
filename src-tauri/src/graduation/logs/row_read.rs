//! Reading one page of rows, and the detail of one call
//! (`GRS-graduation-run-log-storage.md` GRS-FR-DZFW, GRS-FR-VIUD through
//! GRS-FR-ENAT, GRS-FR-XLMB).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::fs::FsAccess;
use crate::implementation_agents::call::{CallPatch, CutText};

use super::detail;
use super::index::{GraduationLogFailure, GraduationLogIndexes};
use super::read::{
    scope_lines, GraduationLogCursor, GraduationLogPassScope, Unread, DEFAULT_LIMIT,
    DIRECTION_AFTER, DIRECTION_BEFORE, ERR_CURSOR_NOT_FOR_THIS_SCOPE, MAX_LIMIT, SEARCH_MATCHED,
    SEARCH_NOT_REQUESTED, SEARCH_NO_MATCH, STATUS_AVAILABLE, STATUS_EMPTY,
};
use super::records::{DetailRef, GraduationLogStream};
use super::rows::{fold, Folded, Row, RowType, Source, CHANNEL_STDERR};
use super::writer::LogPaths;

/// The rows of a run are those of its activity stream, and of no other.
const STREAM: GraduationLogStream = GraduationLogStream::Activity;

pub const ERR_UNKNOWN_FILTER: &str = "unknown_filter";
pub const ERR_UNKNOWN_CALL: &str = "unknown_call";

/// GRS contract surface: `GraduationLogRowFilter`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RowFilter {
    #[default]
    All,
    Messages,
    Calls,
    Problems,
}

impl RowFilter {
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "all" => Some(Self::All),
            "messages" => Some(Self::Messages),
            "calls" => Some(Self::Calls),
            "problems" => Some(Self::Problems),
            _ => None,
        }
    }

    /// GRS-FR-YFXO.
    fn keeps(self, row: &Row) -> bool {
        match self {
            Self::All => true,
            Self::Messages => row.row_type == RowType::Message,
            Self::Calls => {
                row.row_type == RowType::Call
                    || (row.row_type == RowType::Event
                        && matches!(
                            row.kind.as_str(),
                            "tool_call" | "tool_result" | "command" | "file_change"
                        ))
            }
            Self::Problems => match (row.row_type, row.call.as_ref()) {
                (RowType::Call, Some(call)) => call.outcome.is_problem(),
                (RowType::Event, _) => matches!(row.kind.as_str(), "error" | "retry"),
                _ => false,
            },
        }
    }
}

#[derive(PartialEq, Eq)]
struct FoldKey {
    path: PathBuf,
    size: u64,
    modified: Option<SystemTime>,
    latest_sequence: u64,
    phase_id: String,
    scope: GraduationLogPassScope,
    live: bool,
}

/// The newest fold of any scope. One is enough: one window reads one scope.
static LAST_FOLD: Mutex<Option<(FoldKey, Arc<Folded>)>> = Mutex::new(None);

/// The run, the phase and the scope a read names, and where they stand.
pub struct ScopeRead<'a> {
    pub fs: &'a FsAccess,
    pub paths: &'a LogPaths,
    pub indexes: &'a GraduationLogIndexes,
    pub run_id: &'a str,
    pub phase_id: &'a str,
    pub scope: &'a GraduationLogPassScope,
    /// Whether a turn of the scope goes on (GRS-FR-CVXF).
    pub live: bool,
}

impl ScopeRead<'_> {
    /// The scope, folded. A record this build cannot read as an activity is
    /// left out, as it names nothing a row could show.
    ///
    /// A window reads the rows and the outline of one scope after each append.
    /// The second read finds the file unchanged and takes the fold of the first.
    pub(in crate::graduation) fn folded(&self) -> Result<Arc<Folded>, Unread> {
        let key = self.key();
        let held = || LAST_FOLD.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let (Some(key), Some((known, folded))) = (key.as_ref(), held().as_ref()) {
            if key == known {
                return Ok(folded.clone());
            }
        }
        let lines =
            scope_lines(self.fs, self.paths, self.indexes, STREAM, self.phase_id, self.scope)?;
        let records = lines.iter().filter_map(|line| Source::deserialize(&line.value).ok());
        let folded = Arc::new(fold(records, self.live));
        if let Some(key) = key {
            *held() = Some((key, folded.clone()));
        }
        Ok(folded)
    }

    /// What a fold depends on, or `None` where the stream has to be read to know
    /// what to answer.
    fn key(&self) -> Option<FoldKey> {
        let readable =
            self.indexes.log_storage_version == 1 && self.indexes.persistence.is_healthy();
        let path = self.paths.stream(STREAM);
        let info = self.fs.file_info(&path).ok().filter(|_| readable)?;
        Some(FoldKey {
            path,
            size: info.size,
            modified: info.modified,
            latest_sequence: self.latest_sequence(),
            phase_id: self.phase_id.to_string(),
            scope: self.scope.clone(),
            live: self.live,
        })
    }

    pub(super) fn latest_sequence(&self) -> u64 {
        self.indexes.stream(STREAM).latest_sequence
    }
}

/// GRS contract surface: `GraduationLogRow`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GraduationLogRow {
    pub sequence: u64,
    pub updated_sequence: u64,
    pub at: String,
    #[serde(rename = "type")]
    pub row_type: &'static str,
    pub kind: String,
    pub text: String,
    pub step: Option<String>,
    pub parent: Option<GraduationLogRowParent>,
    pub call: Option<GraduationLogRowCall>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GraduationLogRowParent {
    pub sequence: u64,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GraduationLogRowCall {
    pub tool: String,
    pub title: Option<String>,
    pub target: Option<String>,
    pub outcome: &'static str,
    pub exit_code: Option<i64>,
    pub added: Option<u32>,
    pub removed: Option<u32>,
    pub ended_at: Option<String>,
    pub child_count: u64,
    pub detail: &'static str,
}

/// GRS contract surface: `GraduationLogRowPage`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GraduationLogRowPage {
    pub run_id: String,
    pub phase_id: String,
    pub scope: GraduationLogPassScope,
    pub rows: Vec<GraduationLogRow>,
    pub older_cursor: Option<GraduationLogCursor>,
    pub matched_total: u64,
    pub next_after: u64,
    pub oldest_reached: bool,
    pub latest_sequence: u64,
    pub status: String,
    pub search: String,
    pub failure: Option<GraduationLogFailure>,
}

/// What one read of rows asks for beside its scope.
#[derive(Clone, Debug, Default)]
pub struct RowRequest {
    pub cursor: Option<GraduationLogCursor>,
    pub limit: Option<u32>,
    pub query: Option<String>,
    pub filter: RowFilter,
    pub protocol: bool,
    pub parent: Option<u64>,
}

/// GRS-FR-CKGK: whether a row shows `needle`, which is in lower case.
fn shows(row: &Row, needle: &str) -> bool {
    let has = |text: &str| text.to_lowercase().contains(needle);
    match row.call.as_ref() {
        Some(call) => {
            has(&call.tool)
                || call.title.as_deref().is_some_and(has)
                || call.target.as_deref().is_some_and(has)
        }
        None if row.row_type == RowType::Message => has(&row.text),
        None => has(&row.text) || has(&row.kind.replace('_', " ")) || has(&row.kind),
    }
}

/// GRS-FR-VIUD, GRS-FR-BZBG, GRS-FR-YFXO, GRS-FR-CKGK: whether the request
/// asks for a row.
fn wanted(rows: &[Row], row: &Row, request: &RowRequest, needle: Option<&str>) -> bool {
    let narrowed = needle.is_some() || request.filter != RowFilter::All;
    let protocol = row.row_type == RowType::Protocol;
    if protocol {
        let searched_stderr = needle.is_some() && row.channel == CHANNEL_STDERR;
        if request.filter != RowFilter::All || !(request.protocol || searched_stderr) {
            return false;
        }
    }
    let parent = row.parent.map(|at| rows[at].sequence);
    match request.parent {
        Some(asked) if parent != Some(asked) => return false,
        None if !narrowed && parent.is_some() => return false,
        _ => {}
    }
    request.filter.keeps(row) && needle.is_none_or(|needle| shows(row, needle))
}

/// GRS-FR-DZFW: one page of the rows of one scope.
pub fn read_rows(
    read: &ScopeRead<'_>,
    request: &RowRequest,
) -> Result<GraduationLogRowPage, String> {
    // GRS-FR-UEIL: a cursor answers for the run and the stream it names.
    if let Some(cursor) = request.cursor.as_ref() {
        let known = [DIRECTION_AFTER, DIRECTION_BEFORE].contains(&cursor.direction.as_str());
        if cursor.run_id != read.run_id || cursor.stream != STREAM || !known {
            return Err(ERR_CURSOR_NOT_FOR_THIS_SCOPE.to_string());
        }
    }
    let latest_sequence = read.latest_sequence();
    let mut page = GraduationLogRowPage {
        run_id: read.run_id.to_string(),
        phase_id: read.phase_id.to_string(),
        scope: read.scope.clone(),
        rows: Vec::new(),
        older_cursor: None,
        matched_total: 0,
        next_after: latest_sequence,
        oldest_reached: true,
        latest_sequence,
        status: STATUS_EMPTY.to_string(),
        search: SEARCH_NOT_REQUESTED.to_string(),
        failure: None,
    };
    let folded = match read.folded() {
        Ok(folded) => folded,
        Err(unread) => {
            page.status = unread.status.to_string();
            page.failure = unread.failure.map(|failure| *failure);
            return Ok(page);
        }
    };
    let rows = &folded.rows;
    let needle = request.query.as_deref().map(|query| query.trim().to_lowercase());
    let needle = needle.as_deref().filter(|needle| !needle.is_empty());
    let matched: Vec<&Row> = rows.iter().filter(|row| wanted(rows, row, request, needle)).collect();

    // GRS-FR-NSGX: the rows of the scope settle the status, and the query
    // carries its own result beside it.
    if !rows.is_empty() {
        page.status = STATUS_AVAILABLE.to_string();
    }
    if needle.is_some() {
        page.search = if matched.is_empty() { SEARCH_NO_MATCH } else { SEARCH_MATCHED }.to_string();
    }
    page.matched_total = matched.len() as u64;

    let limit = request.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT) as usize;
    let after = request.cursor.as_ref().filter(|cursor| cursor.direction == DIRECTION_AFTER);
    let window: Vec<&Row> = if let Some(cursor) = after {
        // GRS-FR-ENAT: what is new or changed, the earliest change first.
        let mut changed: Vec<&Row> =
            matched.iter().copied().filter(|row| row.updated_sequence > cursor.sequence).collect();
        changed.sort_by_key(|row| row.updated_sequence);
        if let Some(last) = changed.get(limit - 1).filter(|_| changed.len() > limit) {
            // One record can change several rows, and none of them is left out.
            let last = last.updated_sequence;
            changed.retain(|row| row.updated_sequence <= last);
            page.next_after = last;
        }
        changed.sort_by_key(|row| row.sequence);
        changed
    } else {
        let end = match request.cursor.as_ref() {
            Some(cursor) => matched.partition_point(|row| row.sequence < cursor.sequence),
            None => matched.len(),
        };
        matched[end.saturating_sub(limit)..end].to_vec()
    };

    // GRS-FR-OWDT: `older_cursor` is null exactly where the page holds the
    // oldest row.
    let first = window.first().map(|row| row.sequence);
    let older = first.filter(|first| matched.first().is_some_and(|row| row.sequence < *first));
    page.oldest_reached = match (after, first) {
        (Some(_), None) => matched.is_empty(),
        _ => older.is_none(),
    };
    page.older_cursor = older.map(|sequence| GraduationLogCursor {
        run_id: read.run_id.to_string(),
        stream: STREAM,
        direction: DIRECTION_BEFORE.to_string(),
        sequence,
    });
    page.rows = window.into_iter().map(|row| answered(&folded, row)).collect();
    Ok(page)
}

/// A row as a page answers it.
fn answered(folded: &Folded, row: &Row) -> GraduationLogRow {
    GraduationLogRow {
        sequence: row.sequence,
        updated_sequence: row.updated_sequence,
        at: row.at.clone(),
        row_type: row.row_type.as_str(),
        kind: row.kind.clone(),
        text: row.text.clone(),
        step: row.step.map(|at| folded.steps[at].title.clone()),
        parent: row.parent.map(|at| {
            let parent = &folded.rows[at];
            let call = parent.call.as_ref();
            let label = call.and_then(|call| call.title.clone().or_else(|| call.target.clone()));
            GraduationLogRowParent {
                sequence: parent.sequence,
                label: label.or_else(|| call.map(|call| call.tool.clone())).unwrap_or_default(),
            }
        }),
        call: row.call.as_ref().map(|call| GraduationLogRowCall {
            tool: call.tool.clone(),
            title: call.title.clone(),
            target: call.target.clone(),
            outcome: call.outcome.as_str(),
            exit_code: call.exit_code,
            added: call.added,
            removed: call.removed,
            ended_at: call.ended_at.clone(),
            child_count: call.child_count,
            detail: call.detail_state(),
        }),
    }
}

/// GRS contract surface: `GraduationCallDetail`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GraduationCallDetail {
    pub sequence: u64,
    pub state: String,
    pub input: Option<CutText>,
    pub output: Option<CutText>,
    pub patch: Option<CallPatch>,
}

/// GRS-FR-XLMB: the detail of the call that began at `sequence`.
pub fn read_call_detail(
    read: &ScopeRead<'_>,
    sequence: u64,
) -> Result<GraduationCallDetail, String> {
    let folded = read.folded().map_err(|_| ERR_UNKNOWN_CALL.to_string())?;
    let call = folded
        .rows
        .iter()
        .find(|row| row.sequence == sequence)
        .and_then(|row| row.call.as_ref())
        .ok_or_else(|| ERR_UNKNOWN_CALL.to_string())?;
    let held = |at: &Option<(String, DetailRef)>| {
        let (record_id, at) = at.as_ref()?;
        detail::read(read.fs, read.paths, record_id, *at)
    };
    let (started, ended) = (held(&call.started), held(&call.ended));
    let state = match call.detail_state() {
        "kept" if started.is_none() && ended.is_none() => "not_kept",
        state => state,
    };
    let (started, ended) = (started.unwrap_or_default(), ended.unwrap_or_default());
    Ok(GraduationCallDetail {
        sequence,
        state: state.to_string(),
        input: started.input.or(ended.input),
        output: ended.output,
        patch: ended.patch.or(started.patch),
    })
}
