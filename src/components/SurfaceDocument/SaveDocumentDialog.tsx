/**
 * The save dialog of the document view (`SDV-surface-document-view.md`
 * SDV-FR-JUWO to SDV-FR-SYSU). It has the two inputs of the New File window
 * (`NFI-new-file.md` NFI-FR-04), and its values live in the store of the view.
 */
import { useEffect } from "react";

import type { ProjectFolders } from "../../hooks/useProjectFolders";
import { isImeComposing } from "../../imeComposition";
import {
  cancelSaveDialog,
  changeSaveDraft,
  isSavableName,
  saveSurfaceDocument,
  type SaveDraft,
} from "../../state/surfaceDocument";
import type { TreeNode } from "../../types";
import { FocusTrapDialog } from "../FocusTrapDialog";
import { Icon } from "../icons";

export function SaveDocumentDialog({
  draft,
  projectFolders: { folders, ensureFresh },
  onSaved,
}: {
  draft: SaveDraft;
  projectFolders: ProjectFolders;
  onSaved: (node: TreeNode) => void;
}) {
  // The folder list is read again only where it can be old.
  useEffect(() => ensureFresh(), [ensureFresh]);
  const ready = isSavableName(draft.name) && !draft.saving;
  const save = () => void saveSurfaceDocument(onSaved);
  return (
    <div
      className="scrim"
      onClick={(e) => {
        if (e.target === e.currentTarget) cancelSaveDialog();
      }}
    >
      <FocusTrapDialog
        className="modal"
        aria-labelledby="save-document-title"
        aria-busy={draft.saving}
        onClose={cancelSaveDialog}
      >
        <div className="modal__head">
          <Icon.Doc size={14} />
          <div className="modal__title" id="save-document-title">
            Save to project
          </div>
        </div>
        <div className="modal__body">
          <div className="picker-field">
            <label className="picker-field__label" htmlFor="save-document-location">
              Location
            </label>
            <select
              id="save-document-location"
              className="select"
              value={draft.location}
              disabled={draft.saving}
              onChange={(e) => changeSaveDraft({ location: e.target.value })}
            >
              <option value="">(project root)</option>
              {folders.map((folder) => (
                <option key={folder.path} value={folder.path}>
                  {folder.label}
                </option>
              ))}
            </select>
          </div>
          <div className="picker-field">
            <label className="picker-field__label" htmlFor="save-document-name">
              Name
            </label>
            <input
              id="save-document-name"
              className="input input--mono"
              autoFocus
              value={draft.name}
              disabled={draft.saving}
              aria-describedby={draft.error ? "save-document-error" : undefined}
              onChange={(e) => changeSaveDraft({ name: e.target.value })}
              onKeyDown={(e) => {
                if (e.key !== "Enter" || isImeComposing(e)) return;
                // The same press must not reach the button that the confirmation
                // of the write puts the focus on.
                e.preventDefault();
                if (ready) save();
              }}
            />
          </div>
          {draft.error !== null && (
            <div className="surface-document__error" id="save-document-error" role="alert">
              {draft.error}
            </div>
          )}
        </div>
        <div className="modal__actions">
          <button className="btn btn--ghost" disabled={draft.saving} onClick={cancelSaveDialog}>
            Cancel
          </button>
          <button className="btn btn--primary" disabled={!ready} onClick={save}>
            Save
          </button>
        </div>
      </FocusTrapDialog>
    </div>
  );
}
