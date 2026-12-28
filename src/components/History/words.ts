/**
 * The words of the History viewer: the refusals of `HIS-history.md` HIS-FR-MRTD
 * and HIS-FR-EPWC as sentences, and the rule that decides when a version can be
 * restored (`HVW-history-viewer.md` HVW-FR-XOFN).
 */
import { ERR_NOT_A_REPOSITORY } from "../../comparison";
import type { EntityVersion, EntityVersions } from "../../types";

/** HVW-FR-XOFN: the artifact has an edit that is not saved. */
export const ERR_UNSAVED_EDIT = "unsaved_edit";

export function historyErrorText(error: unknown): string {
  const raw = String(error instanceof Error ? error.message : (error ?? "")).replace(/^Error:\s*/, "");
  switch (raw) {
    case ERR_NOT_A_REPOSITORY:
      return "This project is not a Git repository, so its files have no history.";
    case "unknown_version":
      return "The present branch does not hold this version.";
    case "version_has_no_file":
      return "This version deleted the file, so there is nothing to restore.";
    case "uncommitted_changes":
      return "The file has changes that are not committed. Commit them or roll them back first.";
    case ERR_UNSAVED_EDIT:
      return "The file has an edit that is not saved. Save it and commit it first.";
    case "nothing_to_restore":
      return "The branch holds this content now.";
    case "detached_head":
      return "No branch is checked out, so there is no branch for the new commit.";
    case "in_submodule":
      return "The file is in a submodule. Restore it in the repository of the submodule.";
    case "path escapes project root":
      return "The file is outside the project.";
    default:
      return raw;
  }
}

/** HVW-FR-XOFN: why the version cannot be restored now, or null. */
export function restoreBlock(
  version: EntityVersion,
  list: EntityVersions | null,
  unsaved: boolean,
): string | null {
  if (version.status === "deleted") return historyErrorText("version_has_no_file");
  // The list is read again when the branch moves, and the version of the tab is not.
  const now = list?.versions.find((known) => known.hash === version.hash) ?? version;
  if (now.isCurrent) return historyErrorText("nothing_to_restore");
  if (list && !list.branch) return historyErrorText("detached_head");
  if (unsaved) return historyErrorText(ERR_UNSAVED_EDIT);
  return null;
}
