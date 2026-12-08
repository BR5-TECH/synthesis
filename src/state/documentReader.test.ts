// The module stores of the Document tab reader
// (`DTV-document-text-viewer.md` DTV-FR-MICG, DTV-FR-THTI, DTV-FR-XMRL,
// DTV-FR-FOEG; `CVP-conversation-presentation.md` CVP-FR-YITW;
// `CMP-comments-panel.md` CMP-FR-27).
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

import {
  documentEditorKey,
  documentIdOfKey,
  documentReaderSessions,
  documentReaderTransport,
  documentSessionKey,
  forgetDocumentSessions,
} from "./documentReader";
import {
  configureDocumentRoutes,
  documentRequestsVersion,
  openCollectionDocument,
  openCollectionDocumentById,
  requestDocumentDiscussion,
  requestDocumentFragment,
  resetDocumentRoutes,
  subscribeDocumentRequests,
  takeDocumentDiscussion,
  takeDocumentFragment,
} from "./documentRoutes";
import {
  documentsPublished,
  isOwnerAvailable,
  ownerLabelOf,
  publishKnownDocuments,
  resetOwnerAvailability,
} from "./ownerAvailability";
import { resetLogBufferForTest } from "../logging";
import type { DocumentEntry } from "../types";

const A = "doc-aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const B = "doc-bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

beforeEach(() => {
  resetLogBufferForTest();
  invokeMock.mockReset();
  invokeMock.mockImplementation(async (cmd: string) =>
    cmd === "append_log_records" ? undefined : Promise.reject(new Error(`unexpected ${cmd}`)),
  );
  for (const key of documentReaderSessions.allIds()) documentReaderSessions.forget(key);
  resetDocumentRoutes();
  configureDocumentRoutes(null);
  resetOwnerAvailability();
});
afterEach(() => {
  resetLogBufferForTest();
});

describe("the reader's session keys (DTV-FR-MICG)", () => {
  it("DTV-FR-MICG: a Markdown document is keyed .md and a text document .txt, and the key gives the id back", () => {
    expect(documentEditorKey(A, "markdown")).toBe(`${A}.md`);
    expect(documentEditorKey(A, "text")).toBe(`${A}.txt`);
    expect(documentIdOfKey(`${A}.md`)).toBe(A);
    expect(documentIdOfKey(`${A}.txt`)).toBe(A);
    expect(documentIdOfKey(A)).toBe(A);
  });

  it("DTV-FR-THOH: the session key of a document is found once its text is adopted", () => {
    expect(documentSessionKey(A)).toBeNull();
    documentReaderSessions.adoptLoad(`${A}.txt`, "x", "r1");
    expect(documentSessionKey(A)).toBe(`${A}.txt`);
    expect(documentSessionKey(B)).toBeNull();
  });
});

describe("the reader's transport (DTV-FR-SQNK, DTV-FR-THTI)", () => {
  it("DTV-FR-SQNK: a load reads the document by its id, with the revision as the checksum", async () => {
    invokeMock.mockImplementation(async (cmd: string, args: { id?: string }) => {
      if (cmd === "read_document") {
        return { id: args.id, name: "a.md", path: "/r/a.md", format: "markdown", text: "# A", revision: "r7" };
      }
      return undefined;
    });
    await expect(documentReaderTransport.load(`${A}.md`)).resolves.toEqual({ body: "# A", checksum: "r7" });
    expect(invokeMock).toHaveBeenCalledWith("read_document", { id: A });
  });

  it("DTV-FR-THTI: a save is refused and sends nothing, and the transport says it is read-only", async () => {
    await expect(documentReaderTransport.save(`${A}.md`, "x")).rejects.toThrow();
    expect(invokeMock.mock.calls.filter((c) => c[0] !== "append_log_records")).toEqual([]);
    expect(documentReaderTransport.readOnly).toBe(true);
    expect(documentReaderTransport.watchesExternalChanges).toBe(false);
  });
});

describe("forgetDocumentSessions (DTV-FR-XMRL)", () => {
  it("DTV-FR-XMRL: keeps the sessions of the open documents and forgets every other", () => {
    documentReaderSessions.adoptLoad(`${A}.md`, "a", "r1");
    documentReaderSessions.adoptLoad(`${B}.txt`, "b", "r1");
    forgetDocumentSessions(new Set([A]));
    expect(documentReaderSessions.allIds()).toEqual([`${A}.md`]);
    forgetDocumentSessions(new Set());
    expect(documentReaderSessions.allIds()).toEqual([]);
  });
});

describe("the document routes (DTV-FR-FOEG, CVP-FR-YITW)", () => {
  it("DTV-FR-FOEG, CVP-FR-YITW: with no shell, a route opens nothing and does not throw", () => {
    expect(() => openCollectionDocument({ id: A } as DocumentEntry)).not.toThrow();
    expect(() => openCollectionDocumentById(A)).not.toThrow();
  });

  it("DTV-FR-FOEG, CVP-FR-YITW: the configured shell receives each route", () => {
    const open = vi.fn<(entry: DocumentEntry) => void>();
    const openById = vi.fn<(id: string) => void>();
    configureDocumentRoutes({ open, openById });
    openCollectionDocument({ id: A } as DocumentEntry);
    openCollectionDocumentById(B);
    expect(open).toHaveBeenCalledWith({ id: A });
    expect(openById).toHaveBeenCalledWith(B);
  });

  it("CVP-FR-YITW, DTV-FR-FOEG: each request is taken one time, by its own document, and wakes the listeners", () => {
    const listener = vi.fn();
    const unsubscribe = subscribeDocumentRequests(listener);
    const before = documentRequestsVersion();
    requestDocumentDiscussion(A, "disc-1");
    requestDocumentFragment(A, "Setup");
    expect(listener).toHaveBeenCalledTimes(2);
    expect(documentRequestsVersion()).toBe(before + 2);

    expect(takeDocumentDiscussion(B)).toBeNull();
    expect(takeDocumentFragment(B)).toBeNull();
    expect(takeDocumentDiscussion(A)).toBe("disc-1");
    expect(takeDocumentDiscussion(A)).toBeNull();
    expect(takeDocumentFragment(A)).toBe("Setup");
    expect(takeDocumentFragment(A)).toBeNull();

    unsubscribe();
    requestDocumentDiscussion(A, "disc-2");
    expect(listener).toHaveBeenCalledTimes(2);
  });

  it("CVP-FR-YITW: a later request for the same document replaces the earlier one", () => {
    requestDocumentDiscussion(A, "disc-1");
    requestDocumentDiscussion(A, "disc-2");
    expect(takeDocumentDiscussion(A)).toBe("disc-2");
  });
});

describe("the owner facts of a document (CMP-FR-27, CVP-FR-YITW)", () => {
  const target = (documentId: string) => ({ kind: "document", documentId }) as const;

  it("CMP-FR-27, CVP-FR-YITW: before the collection is published, a document owner is available and is called Document", () => {
    expect(documentsPublished()).toBe(false);
    expect(isOwnerAvailable(target(A))).toBe(true);
    expect(ownerLabelOf(target(A))).toBe("Document");
  });

  it("CMP-FR-27, CVP-FR-YITW: an available document gives its file name, and an unavailable or absent one is unavailable", () => {
    publishKnownDocuments([
      { id: A, name: "notes.md", status: "available" },
      { id: B, name: "gone.md", status: "unavailable" },
    ]);
    expect(documentsPublished()).toBe(true);
    expect(ownerLabelOf(target(A))).toBe("notes.md");
    expect(isOwnerAvailable(target(A))).toBe(true);
    expect(isOwnerAvailable(target(B))).toBe(false);
    expect(ownerLabelOf(target(B))).toBe("Document");
    expect(isOwnerAvailable(target("doc-cccccccccccccccccccccccccccccccc"))).toBe(false);
  });

  it("CVP-FR-YITW: a reset forgets the documents", () => {
    publishKnownDocuments([{ id: A, name: "notes.md", status: "available" }]);
    resetOwnerAvailability();
    expect(documentsPublished()).toBe(false);
    expect(isOwnerAvailable(target("doc-cccccccccccccccccccccccccccccccc"))).toBe(true);
  });
});
