/**
 * The document view (`SDV-surface-document-view.md` SDV-FR-JEQZ to
 * SDV-FR-MFPS): a report of a conversation on the Editor's own surface in
 * read-only mode, in the frame of the diagram viewer.
 */
import { useEffect, useMemo, useRef } from "react";

import { TabScrollScope } from "../../hooks/useRememberedScroll";
import {
  SURFACE_DOCUMENT_KEY,
  closeSurfaceDocument,
  exportSurfaceDocument,
  isSurfaceDocumentFindOpen,
  showSaveDialog,
  surfaceDocumentSessions,
  toggleSurfaceDocumentFind,
  type SurfaceDocument,
} from "../../state/surfaceDocument";
import { OverlayFrame } from "../DiagramEditor/OverlayFrame";
import { readerImageHost } from "../DocumentViewer";
import { Editor } from "../Editor";
import { windowLinkOpener, type LinkHost } from "../linkFollow";

/** The parts of the view that answer Escape themselves while they are open. */
const OWN_ESCAPE = '.toc:has([aria-expanded="true"])';

export function SurfaceDocumentView({ document: shown }: { document: SurfaceDocument }) {
  const bodyRef = useRef<HTMLDivElement>(null);

  // SDV-FR-HBNH: the text takes the focus, so the keyboard scrolls it at once.
  const focusText = () => {
    const body = bodyRef.current;
    const text = body?.querySelector<HTMLElement>('[role="region"], textarea');
    (text ?? body)?.focus({ preventScroll: true });
  };
  useEffect(focusText, []);

  // SDV-FR-SCQM: a report stands at the root of the project.
  const linkHost = useMemo<LinkHost>(() => {
    const opener = windowLinkOpener();
    return {
      base: { fileDir: opener ? "" : null, roots: opener?.roots ?? [] },
      selfPath: null,
      openFile: opener
        ? (path, fragment) => opener.openFile(path, fragment, () => closeSurfaceDocument("link"))
        : undefined,
    };
  }, []);

  return (
    <OverlayFrame
      label={shown.title}
      className="surface-document"
      scrimTestId="surface-document-scrim"
      home={bodyRef}
      selectable=".surface-document__body"
      keepsEscape={(target) => target.closest(OWN_ESCAPE) !== null}
      onClose={(reason) => {
        // SDV-FR-CWGF: Escape closes an open Find panel first.
        if (reason === "escape" && isSurfaceDocumentFindOpen()) {
          toggleSurfaceDocumentFind();
          focusText();
          return;
        }
        closeSurfaceDocument(reason);
      }}
      controls={
        <>
          <button type="button" className="btn btn--sm" onClick={showSaveDialog}>
            Save to project
          </button>
          <button type="button" className="btn btn--sm" onClick={exportSurfaceDocument}>
            Export…
          </button>
        </>
      }
    >
      <div
        ref={bodyRef}
        className="surface-document__body"
        data-testid="surface-document"
        tabIndex={-1}
      >
        <TabScrollScope tabId={SURFACE_DOCUMENT_KEY}>
          <Editor
            artifactId={SURFACE_DOCUMENT_KEY}
            artifactName={shown.title}
            sessions={surfaceDocumentSessions}
            reader
            readOnly
            showComments={false}
            showActions={false}
            toc
            linkHost={linkHost}
            imageHost={readerImageHost}
          />
        </TabScrollScope>
      </div>
    </OverlayFrame>
  );
}
