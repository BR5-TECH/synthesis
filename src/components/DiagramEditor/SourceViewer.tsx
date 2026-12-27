/**
 * The viewer of a diagram of a conversation (`EDT-editor.md` EDT-FR-VKHL): a
 * diagram of a comment (`CMT-comments.md` CMT-FR-CSMS) or of an agent surface
 * (`ASF-agent-surfaces.md` ASF-FR-PDOK).
 *
 * It is the viewer overlay of a fence, drawn for a source that has no fence and
 * does not change while the viewer is open.
 */
import { useEffect, useSyncExternalStore } from "react";

import { CalmViewerView } from "./CalmViewer";
import { MermaidViewerView } from "./DiagramViewer";
import {
  closeDiagramSource,
  diagramSourceRequest,
  subscribeDiagramSource,
  type DiagramSourceRequest,
} from "./store";

/** The main window mounts one host. */
export function DiagramSourceHost() {
  const request = useSyncExternalStore(subscribeDiagramSource, diagramSourceRequest);
  return request ? <SourceViewerOverlay key={request.id} request={request} /> : null;
}

function SourceViewerOverlay({ request }: { request: DiagramSourceRequest }) {
  const { figure } = request;
  // EDT-FR-VKHL: the focus goes back to the View button of the diagram.
  useEffect(
    () => () => figure?.querySelector<HTMLElement>(".mermaid-view")?.focus({ preventScroll: true }),
    [figure],
  );
  const View = request.kind === "calm" ? CalmViewerView : MermaidViewerView;
  return (
    <View
      source={request.source}
      onClose={(reason) => {
        closeDiagramSource(reason);
        // GPR-FR-ILUL: only a close by the author, not one by another overlay.
        request.reopen?.();
      }}
    />
  );
}
