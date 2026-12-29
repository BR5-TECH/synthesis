/**
 * The document view (`SDV-surface-document-view.md` SDV-FR-JEQZ to
 * SDV-FR-MFPS): a report of a conversation on the Editor's own surface in
 * read-only mode, in the frame of the diagram viewer.
 */
import { useEffect, useMemo, useRef, useSyncExternalStore } from "react";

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
import { readerImageHost } from "../documentImages";
import { Editor } from "../Editor";
import { windowLinkOpener, type LinkHost } from "../linkFollow";

/** The parts of the view that answer Escape themselves while they are open. */
const OWN_ESCAPE = '.toc:has([aria-expanded="true"])';

/**
 * The part of the view that scrolls: the rich text, or the source. The rich text
 * stays in the page, hidden, while the source shows.
 */
function textOf(body: HTMLElement | null): HTMLElement | null {
  const source = surfaceDocumentSessions.get(SURFACE_DOCUMENT_KEY)?.mode === "text";
  return body?.querySelector<HTMLElement>(source ? ".editor__source" : '[role="region"]') ?? null;
}

/** SDV-FR-JNYV: a report is no file, so its paths start at the project root. */
const REPORT_IMAGES = readerImageHost(null);

export function SurfaceDocumentView({ document: shown }: { document: SurfaceDocument }) {
  const bodyRef = useRef<HTMLDivElement>(null);

  // SDV-FR-HBNH: the text takes the focus, so the keyboard scrolls it at once.
  // The source field comes a moment after the view.
  const focusText = () => textOf(bodyRef.current)?.focus({ preventScroll: true });
  useEffect(() => {
    const body = bodyRef.current;
    if (!body) return;
    if (textOf(body)) return focusText();
    body.focus({ preventScroll: true });
    const observer = new MutationObserver(() => {
      if (!textOf(body)) return;
      observer.disconnect();
      if (document.activeElement === body) focusText();
    });
    observer.observe(body, { childList: true, subtree: true });
    return () => observer.disconnect();
  }, []);

  // SDV-FR-CWGF: each way to close the Find panel gives the focus back to the text.
  const finding = useSyncExternalStore(
    surfaceDocumentSessions.subscribe,
    isSurfaceDocumentFindOpen,
  );
  const wasFinding = useRef(finding);
  useEffect(() => {
    if (wasFinding.current && !finding) focusText();
    wasFinding.current = finding;
  }, [finding]);

  /** Where the frame puts a focus that went out of the view. */
  const home = useMemo(
    () => ({
      get current() {
        return textOf(bodyRef.current) ?? bodyRef.current;
      },
    }),
    [],
  );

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
      home={home}
      selectable=".surface-document__body"
      keepsEscape={(target) => target.closest(OWN_ESCAPE) !== null}
      onClose={(reason) => {
        // SDV-FR-CWGF: Escape closes an open Find panel first.
        if (reason === "escape" && isSurfaceDocumentFindOpen()) {
          toggleSurfaceDocumentFind();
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
            imageHost={REPORT_IMAGES}
          />
        </TabScrollScope>
      </div>
    </OverlayFrame>
  );
}
