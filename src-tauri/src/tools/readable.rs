//! The readable files of the project (`RFT-read-file-tool.md` RFT-FR-KVTB,
//! RFT-FR-GPAX, RFT-FR-WJXE, RFT-FR-ZHQN; `MDT-measure-document-tool.md` MDT-FR-UYKC).
//!
//! An agent in a discussion judges from the specifications and the documents,
//! and has no access to the source code. So a tool that takes a path reads a
//! file that the project gives a type, and no other.

use std::path::Path;

use super::{FixedKind, ToolRefusal};
use crate::fs::RootFs;

/// RFT-FR-WJXE: the words of the not-an-artifact refusal.
pub(crate) const NOT_AN_ARTIFACT: &str = "That file has no type in this project, so this tool does not read it. Source code is always such a file, and you have no access to it: work from the specifications and the documents. When the file is a document that you need, ask the author to give it, or its folder, the type Document in the Project panel, and then call again.";

/// RFT-FR-KVTB, RFT-FR-WJXE: refuse `absolute`, a file below `root`, unless it is
/// a readable file. `input_files` are the input files of the turn (RFT-FR-GPAX).
///
/// `root` is the application's own root of the project and not the one of the
/// agent session. The assigned types and the HLD files are in the synthesis root,
/// which a session cannot reach (FSA-FR-29). Nothing that this function reads
/// goes to the agent. It uses no index, so a type that the author gives applies
/// to the next call (RFT-FR-ZHQN).
pub(crate) fn require_readable(
    root: &RootFs,
    absolute: &Path,
    input_files: &[String],
) -> Result<(), ToolRefusal> {
    let rel = absolute.strip_prefix(root.path()).map_err(|_| ToolRefusal::PathOutsideProject)?;
    let rel = crate::scanning::to_forward(rel);
    if input_files.contains(&rel)
        || crate::artifacts::resolved_type(root, &rel).is_some()
        || crate::factory::hld_text::is_hld_file(root, &rel)
    {
        return Ok(());
    }
    Err(ToolRefusal::Fixed {
        kind: FixedKind::InvalidArgs,
        message: NOT_AN_ARTIFACT,
        code: "not_an_artifact",
        retryable: true,
    })
}
