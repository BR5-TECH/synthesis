/**
 * The reader tab for a Markdown or text document of the collection
 * (`../../../specifications/ui/DTV-document-text-viewer.md`).
 *
 * The tab shows its document on the Editor's own surface in read-only mode
 * (DTV-FR-MICG), so it has the Editor's diagrams, frontmatter region, table of
 * contents, links, Find, and zoom. Its discussion column sits beside it
 * (DTV-FR-JPNW).
 *
 * The text comes from `read_document`, through `useDocumentLoad`, which
 * follows the collection. Each new revision is adopted into the document's
 * read-only session (`documentReader.ts`). The Editor stays mounted while a new
 * revision is adopted, so the scroll position and the Rich or Source choice
 * stay as they were (DTV-FR-SAIG).
 */
import { type ReactNode, useCallback, useLayoutEffect, useMemo, useState } from "react";
import * as api from "../../api";
import { useDocumentLoad } from "../../hooks/useDocumentLoad";
import { logDebug, logError, logInfo, logWarn } from "../../logging";
import {
  documentEditorKey,
  documentIdOfKey,
  documentReaderSessions,
} from "../../state/documentReader";
import {
  openCollectionDocument,
  requestDocumentFragment,
  takeDocumentFragment,
} from "../../state/documentRoutes";
import { showLinkRefused } from "../../state/linkToasts";
import type { DocumentText } from "../../types";
import { Editor } from "../Editor";
import type { EditorImageHost } from "../hostImages";
import { useLinkOpener, type LinkHost, type LinkOpener } from "../linkFollow";
import { classifyDocumentLink, normaliseAbsolutePath } from "../markdownLinks";
import { DocumentDiscussionSplit, useDocumentDiscussion } from "./DocumentDiscussion";

const UNAVAILABLE_CAUSES =
  "The file may have been moved, deleted, or made unreadable, it may not be valid UTF-8 text, or its source may have been removed.";

function isTextFormat(data: DocumentText): boolean {
  return data.format === "markdown" || data.format === "text";
}

/** A `data:` URI of a raster image type (DTV-FR-SPUB). */
const RASTER_DATA_URI = /^data:image\/(png|jpe?g|gif|webp|bmp|avif)[;,]/i;

/**
 * DTV-FR-SPUB: the image host of the reader. Only a `data:` URI of a raster
 * image type is drawn. Every other destination shows the labelled placeholder,
 * and nothing is requested for it.
 */
export const readerImageHost: EditorImageHost = {
  resolve: (destination) =>
    Promise.resolve(RASTER_DATA_URI.test(destination.trim()) ? destination.trim() : null),
};

/**
 * DTV-FR-FOEG: open the document of the collection at `path`, at its
 * fragment. A path that names no document of the collection is refused.
 */
export function openLinkedDocument(
  path: string,
  fragment: string | null,
  opener: LinkOpener | null,
): void {
  void api
    .listDocuments()
    .then((snapshot) => {
      const entry = snapshot.documents.find((d) => normaliseAbsolutePath(d.path) === path);
      if (!entry) {
        logWarn(["frontend"], "link refused", { reason: "not-a-document", rule: "DTV-FR-FOEG" });
        showLinkRefused("no-file");
        return;
      }
      logDebug(["frontend"], "link to a document", {
        documentId: entry.id,
        fragment: fragment !== null,
        rule: "DTV-FR-FOEG",
      });
      // TAB-FR-UEKW: a Markdown or text document of the worktree opens in the
      // Editor, which takes the fragment from the shell's opener.
      if (entry.format !== "pdf" && entry.project_path && opener) {
        opener.openFile(entry.project_path, fragment);
        return;
      }
      if (fragment !== null && entry.format !== "pdf") {
        requestDocumentFragment(entry.id, fragment);
      }
      openCollectionDocument(entry);
    })
    .catch((e: unknown) => {
      logWarn(["frontend"], "documents could not be listed to follow a link", {
        error: e instanceof Error ? e.name : typeof e,
      });
      showLinkRefused("no-file");
    });
}

/** DTV-FR-FOEG: the fragment a link left for the Document tab of `key`. */
function takeFragmentOfKey(key: string): string | null {
  return takeDocumentFragment(documentIdOfKey(key));
}

/** The document on the Editor's surface, beside its discussion column. */
function Reader({ data }: { data: DocumentText }) {
  const key = documentEditorKey(data.id, data.format);
  /**
   * DTV-FR-SAIG: a revision is adopted into the session before the Editor
   * shows it. A session that already holds this revision, as after a tab
   * switch, is resumed as it is.
   */
  const [adopted, setAdopted] = useState(false);
  useLayoutEffect(() => {
    const session = documentReaderSessions.ensure(key);
    if (!session.loaded || session.baseline !== data.revision) {
      documentReaderSessions.adoptLoad(key, data.text, data.revision);
    }
    setAdopted(true);
  }, [key, data.text, data.revision]);

  const opener = useLinkOpener();
  const documentPath = useMemo(() => normaliseAbsolutePath(data.path), [data.path]);
  // DTV-FR-CRWD: the link rules of this host.
  const linkHost = useMemo<LinkHost>(
    () => ({
      base: { fileDir: null, roots: [] },
      selfPath: documentPath,
      classify: (href) => classifyDocumentLink(href, documentPath),
      openFile: (path, fragment) => openLinkedDocument(path, fragment, opener),
    }),
    [documentPath, opener],
  );

  const discussion = useDocumentDiscussion({
    documentId: data.id,
    name: data.name,
    source: data.text,
    revision: data.revision,
  });

  // DTV-FR-JPNW: the toolbar spans the tab, and the split is below it.
  const hostLayout = useCallback(
    (documentColumn: ReactNode) => (
      <DocumentDiscussionSplit discussion={discussion}>{documentColumn}</DocumentDiscussionSplit>
    ),
    [discussion],
  );

  if (!adopted) {
    return <DocumentDiscussionSplit discussion={discussion}>{null}</DocumentDiscussionSplit>;
  }
  return (
    <div className="document-viewer__surface">
      <Editor
          key={key}
          artifactId={key}
          artifactName={data.name}
          sessions={documentReaderSessions}
          reader
          readOnly
          showComments={false}
          showActions={false}
          toc
          fragmentHost={discussion.fragments.host}
          linkHost={linkHost}
          takePendingFragment={takeFragmentOfKey}
          imageHost={readerImageHost}
          hostSplit={discussion.hostSplit}
          hostLayout={hostLayout}
        />
    </div>
  );
}

function Viewer({ documentId }: { documentId: string }) {
  // Nothing here carries a path, a name, or any part of the text.
  const onLoaded = useCallback((data: DocumentText) => {
    if (!isTextFormat(data)) {
      logError(["frontend"], "document read failed", { reason: "read" });
      return;
    }
    logInfo(["frontend"], "document loaded", {
      format: data.format,
      bytes: new TextEncoder().encode(data.text).length,
    });
  }, []);
  const onFailed = useCallback((_error: unknown, unavailable: boolean) => {
    if (unavailable) {
      logWarn(["frontend"], "document read failed", { reason: "unavailable" });
    } else {
      logError(["frontend"], "document read failed", { reason: "read" });
    }
  }, []);

  const { phase, data } = useDocumentLoad<DocumentText>(
    documentId,
    api.readDocument,
    { onLoaded, onFailed },
  );

  let body;
  if (phase === "loading") {
    body = (
      <div className="document-viewer__state" role="status">
        Loading document…
      </div>
    );
  } else if (phase === "unavailable") {
    body = (
      <div className="document-viewer__state" role="status">
        <p className="document-viewer__state-title">
          This document is unavailable.
        </p>
        <p className="document-viewer__state-detail">{UNAVAILABLE_CAUSES}</p>
      </div>
    );
  } else if (phase === "failed" || data === null || !isTextFormat(data)) {
    body = (
      <div className="document-viewer__state" role="alert">
        The document could not be read.
      </div>
    );
  } else {
    body = <Reader data={data} />;
  }

  return (
    <section className="document-viewer" data-testid="document-text-viewer">
      {body}
    </section>
  );
}

export function DocumentTextViewer({ documentId }: { documentId: string }) {
  // A new document id starts a new reader with its own state.
  return <Viewer key={documentId} documentId={documentId} />;
}
