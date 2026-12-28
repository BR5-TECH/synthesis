/**
 * The document view of a conversation and its save dialog
 * (`SDV-surface-document-view.md`), mounted only while open. The main window
 * mounts one host.
 */
import { useEffect } from "react";

import type { ProjectFolders } from "../../hooks/useProjectFolders";
import { takeSurfaceDocumentFocus, useSurfaceDocumentRequest } from "../../state/surfaceDocument";
import type { TreeNode } from "../../types";
import { DiagramSourceHost } from "../DiagramEditor";
import { SaveDocumentDialog } from "./SaveDocumentDialog";
import { SurfaceDocumentView } from "./SurfaceDocumentView";

export interface SurfaceDocumentHostProps {
  projectFolders: ProjectFolders;
  /** SDV-FR-ORCD: opens the new file and shows it in the Project panel. */
  onSaved: (node: TreeNode) => void;
}

function SurfaceDocumentHost({ projectFolders, onSaved }: SurfaceDocumentHostProps) {
  const request = useSurfaceDocumentRequest();
  // SDV-FR-OYRC: after the view is gone, so the focus trap of it does not hold
  // the focus.
  useEffect(() => {
    if (request === null) takeSurfaceDocumentFocus()?.focus({ preventScroll: true });
  }, [request]);
  if (request === null) return null;
  if (request.save !== null) {
    return (
      <SaveDocumentDialog draft={request.save} projectFolders={projectFolders} onSaved={onSaved} />
    );
  }
  return <SurfaceDocumentView key={request.id} document={request.document} />;
}

/** The large views of what a conversation shows: a diagram, and a document. */
export function ConversationViewHosts(props: SurfaceDocumentHostProps) {
  return (
    <>
      {/* EDT-FR-VKHL: the viewer of a diagram of a conversation. */}
      <DiagramSourceHost />
      <SurfaceDocumentHost {...props} />
    </>
  );
}
