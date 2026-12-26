//! The diagram edits that a call carries beside its text (PPC-FR-WJHB).
//!
//! One wish of the author can change a text and the drawing that shows it. Both
//! then go in one proposal, so that the author gets one set to decide. The rules
//! of a diagram edit are those of `propose_diagram_changes`, and its code gives
//! them here.

use super::*;
use crate::tools::propose_diagram_changes::{self as diagram_tool, DiagramArg};

const DIAGRAMS_DESCRIPTION: &str = "The edits to Mermaid and CALM diagrams of the file, beside `hunks`, where one wish changes the text and a diagram. Give in `before` the current source of the diagram, copied character for character from the file, and in `after` its complete new source, with no fence markers. To remove a diagram, give `before` alone. To add one, give `after`, put the exact text it follows in `after_text`, and give `kind` `calm` for a CALM diagram. Keep the id of each step that stays, and give a new step a new id. The new source must be valid. Leave it out when you pass `content` or `updates`.";

/// TLC-FR-06: the schema of `diagrams`.
pub(super) fn schema() -> serde_json::Value {
    serde_json::json!({
        "type": "array",
        "description": DIAGRAMS_DESCRIPTION,
        "items": diagram_tool::diagram_schema(),
    })
}

/// The schema of `diagrams` in one entry of `documents`. The texts of the fields
/// stand in [`schema`], so a turn does not pay for them two times.
pub(super) fn schema_of_entry() -> serde_json::Value {
    let mut item = diagram_tool::diagram_schema();
    if let Some(item) = item.as_object_mut() {
        item.remove("description");
        for field in item["properties"].as_object_mut().into_iter().flat_map(|p| p.values_mut()) {
            field.as_object_mut().map(|field| field.remove("description"));
        }
    }
    serde_json::json!({
        "type": "array",
        "description": "As `diagrams`: the edits to the diagrams of this file.",
        "items": item,
    })
}

/// The changes of one file in one list: its text hunks, and then its diagram
/// hunks. A diagram source that does not pass is refused with its place.
pub(super) fn hunks_of(
    root: &crate::fs::RootFs,
    path: &str,
    texts: &[PromptHunkArg],
    diagrams: &[DiagramArg],
) -> Result<Vec<ProposedHunk>, ToolRefusal> {
    let mut hunks: Vec<ProposedHunk> = texts.iter().map(PromptHunkArg::to_proposed).collect();
    if !diagrams.is_empty() {
        hunks.extend(diagram_tool::hunks_for_file(root, path, diagrams)?);
    }
    Ok(hunks)
}

/// The refusal of a recording in the terms of the list that the model sent. A
/// place after the text hunks is the place of a diagram edit. A `content` call
/// has no list, so its refusal stays as it is.
pub(super) fn refusal_in(refusal: RecordRefusal, hunks: &[ProposedHunk]) -> ToolRefusal {
    let texts = hunks.iter().filter(|hunk| !hunk.diagram).count();
    let place = refusal.place().filter(|_| !hunks.is_empty());
    let Some(at) = place else { return refusal_for(refusal) };
    if at > texts {
        let refusal = refusal.at_place(at - texts, hunks.len() - texts);
        return diagram_tool::file_refusal(refusal, &hunks[texts..]);
    }
    refusal_for(refusal.at_place(at, texts))
}
