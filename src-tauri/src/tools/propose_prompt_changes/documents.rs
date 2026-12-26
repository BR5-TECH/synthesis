//! The call that names several files (PPC-FR-DKUP, PPC-FR-TOFM).
//!
//! In the Dashboard conversation one wish of the author can touch more than one
//! document. Such a call records one proposal for each file and one comment that
//! carries all of them, or nothing.

use super::*;
use crate::prompt_proposals::{DocumentRefusal, NewPromptProposals, ProposedDocument};

/// PPC-FR-DKUP: how many files one call names.
const FILES: std::ops::RangeInclusive<usize> = 2..=5;

/// PPC-FR-DKUP: a count of files outside [`FILES`].
pub const PROPOSAL_DOCUMENT_COUNT: &str =
    "Give 2 to 5 files in `documents`. For one file, pass `path` with `hunks`.";
/// PPC-FR-DKUP: one proposal for each file, so a file has one entry.
pub const PROPOSAL_DOCUMENT_TWICE: &str =
    "Two entries of `documents` name the same file. Put all the changes of a file in one entry.";
const DOCUMENTS_DESCRIPTION: &str = "Changes to several files in one call, in the Dashboard conversation only, in place of `path`, `hunks`, `diagrams`, `updates`, and `content`: 2 to 5 entries, one for each file, each with its `hunks`, its `diagrams`, or both. The author gets them in one comment and decides each change separately. When one entry is refused, nothing is recorded, and you are told which file to correct.";

/// One file of the call, with its changes.
#[derive(Debug, Clone, Deserialize)]
pub struct DocumentArg {
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub hunks: Vec<PromptHunkArg>,
    /// PPC-FR-WJHB: the diagram edits of this file.
    #[serde(default, deserialize_with = "diagrams_or_none")]
    pub diagrams: Vec<DiagramArg>,
}

/// TLC-FR-06: the schema of `documents`.
pub(super) fn schema() -> serde_json::Value {
    serde_json::json!({
        "type": "array",
        "description": DOCUMENTS_DESCRIPTION,
        "minItems": FILES.start(),
        "maxItems": FILES.end(),
        "items": {
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "As `path`: the prompt or project document of this entry." },
                "hunks": {
                    "type": "array",
                    "description": "As `hunks`: the changes of this file.",
                    "items": { "type": "object", "properties": hunk_properties() },
                },
                "diagrams": diagrams::schema_of_entry(),
            },
            "required": ["path"],
        },
    })
}

/// The refusal of one entry, which names its path (PPC-FR-TOFM).
fn in_document(path: &str, refusal: ToolRefusal) -> ToolRefusal {
    ToolRefusal::InDocument { path: path.to_string(), refusal: Box::new(refusal) }
}

impl<R: tauri::Runtime> ProposePromptChangesTool<R> {
    /// PPC-FR-DKUP: record one proposal for each entry and append one comment.
    pub(super) fn propose_documents(
        &self,
        thread_id: &str,
        args: &ProposePromptChangesArgs,
        documents: &[DocumentArg],
    ) -> Result<ProposePromptChangesOutput, ToolRefusal> {
        // PPC-FR-TOFM: another conversation takes one file for each call.
        if !is_dashboard(&self.origin)
            || args.content.is_some()
            || args.hunks.is_some()
            || !args.diagrams.is_empty()
            || args.updates.is_some()
        {
            return Err(ToolRefusal::InvalidArguments(PROPOSAL_NOT_ONE_FORM));
        }
        if !FILES.contains(&documents.len()) {
            return Err(ToolRefusal::InvalidArguments(PROPOSAL_DOCUMENT_COUNT));
        }
        if args.rationale.trim().is_empty() {
            return Err(ToolRefusal::InvalidArguments(PROMPT_PROPOSAL_RATIONALE_BLANK));
        }
        let paths: Vec<&str> = documents.iter().map(|d| d.path.trim()).collect();
        for (index, path) in paths.iter().enumerate() {
            if paths[..index].contains(path) {
                return Err(ToolRefusal::InvalidArguments(PROPOSAL_DOCUMENT_TWICE));
            }
        }
        let mut hunks: Vec<Vec<ProposedHunk>> = Vec::with_capacity(documents.len());
        for (document, path) in documents.iter().zip(&paths) {
            let refused = |refusal| in_document(path, refusal);
            if document.hunks.is_empty() && document.diagrams.is_empty() {
                return Err(refused(ToolRefusal::InvalidArguments(PROPOSAL_NO_HUNKS)));
            }
            if !is_project_relative(path) {
                return Err(refused(ToolRefusal::PromptProposalPathMissing));
            }
            self.refuse_unreachable_file(path, !document.hunks.is_empty()).map_err(refused)?;
            let of_file =
                diagrams::hunks_of(&self.roots.worktree, path, &document.hunks, &document.diagrams);
            hunks.push(of_file.map_err(refused)?);
        }
        // PPC-FR-HMEH: the rationale is the body of the one comment.
        if crate::comments::spoken_part(&args.rationale).is_none() {
            return Err(ToolRefusal::InvalidArguments(RATIONALE_NO_SPOKEN_PART));
        }
        let proposed: Vec<ProposedDocument<'_>> = paths
            .iter()
            .zip(&hunks)
            .map(|(path, hunks)| ProposedDocument {
                artifact_id: path,
                change: ProposedChange::Hunks(hunks),
            })
            .collect();
        let recorded = prompt_proposals::record_prompt_proposals(
            &self.app,
            &self.roots.worktree,
            &self.roots.store,
            NewPromptProposals {
                documents: &proposed,
                rationale: &args.rationale,
                agent: &self.author,
                thread_id,
            },
        )
        .map_err(|DocumentRefusal { index, refusal }| {
            match index.and_then(|index| paths.get(index).zip(hunks.get(index))) {
                Some((path, hunks)) => in_document(path, diagrams::refusal_in(refusal, hunks)),
                None => refusal_for(refusal),
            }
        })?;
        // CVL-FR-15: set only after every record and the comment have landed.
        self.proposed.store(true, Ordering::SeqCst);
        let proposal_ids: Vec<String> = recorded.into_iter().map(|record| record.id).collect();
        let proposal_id = proposal_ids.first().cloned().unwrap_or_default();
        Ok(ProposePromptChangesOutput { proposed: true, proposal_id, proposal_ids })
    }
}
