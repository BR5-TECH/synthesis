/**
 * The read-only sessions of the Document tab
 * (`../../specifications/ui/DTV-document-text-viewer.md` DTV-FR-MICG,
 * DTV-FR-THTI, DTV-FR-SAIG, DTV-FR-XMRL).
 *
 * The Document tab shows its document on the Editor's own surface. The Editor
 * reads its document through an `EditSessionStore`, so the reader keeps one
 * store of its own. Its transport reads through `"read document (id)"` and
 * writes nothing. The store lives outside the shell's artifact sessions, so a
 * save-before-close or a teardown sweep never sees a document.
 *
 * The session key is the document id with the suffix of its shape: `.md` for
 * a Markdown document and `.txt` for a text document. The Editor reads the
 * shape of its file from the key (ESH-FR-BLTT).
 */
import * as api from "../api";
import { EditSessionStore } from "./editSessions";
import type { DocumentTransport } from "./documentTransport";
import type { DocumentFormat } from "../types";

const MARKDOWN_SUFFIX = ".md";
const TEXT_SUFFIX = ".txt";

/** The document id that a session key names. */
export function documentIdOfKey(key: string): string {
  if (key.endsWith(MARKDOWN_SUFFIX)) return key.slice(0, -MARKDOWN_SUFFIX.length);
  if (key.endsWith(TEXT_SUFFIX)) return key.slice(0, -TEXT_SUFFIX.length);
  return key;
}

/** The session key of one document. */
export function documentEditorKey(documentId: string, format: DocumentFormat): string {
  return `${documentId}${format === "markdown" ? MARKDOWN_SUFFIX : TEXT_SUFFIX}`;
}

/** DTV-FR-SQNK / DTV-FR-THTI: reads through the collection, and never writes. */
export const documentReaderTransport: DocumentTransport = {
  load: async (key) => {
    const text = await api.readDocument(documentIdOfKey(key));
    return { body: text.text, checksum: text.revision };
  },
  save: () => Promise.reject(new Error("a document of the collection is read-only")),
  watchesExternalChanges: false,
  readOnly: true,
};

/** The one store of the Document tabs. Nothing in it is ever written. */
export const documentReaderSessions = new EditSessionStore(documentReaderTransport, false);

/**
 * DTV-FR-THOH: the session key of the document open in a Document tab, or
 * null while no text of it is loaded.
 */
export function documentSessionKey(documentId: string): string | null {
  return documentReaderSessions.allIds().find((key) => documentIdOfKey(key) === documentId) ?? null;
}

/**
 * DTV-FR-XMRL: the session of a document belongs to its tab. It goes when the
 * tab closes, so a new tab for the same document starts in the rich view.
 */
export function forgetDocumentSessions(keep: ReadonlySet<string>): void {
  for (const key of documentReaderSessions.allIds()) {
    if (!keep.has(documentIdOfKey(key))) documentReaderSessions.forget(key);
  }
}
