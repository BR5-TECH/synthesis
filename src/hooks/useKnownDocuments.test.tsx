// The shell publishes the documents of the collection to the owner facts
// (`CMP-comments-panel.md` CMP-FR-27, `CVP-conversation-presentation.md`
// CVP-FR-YITW).
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, renderHook, waitFor } from "@testing-library/react";

import type { DocumentEntry, DocumentsSnapshot } from "../types";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
type Handler = (event: { payload: DocumentsSnapshot }) => void;
let handlers: Handler[] = [];
vi.mock("@tauri-apps/api/event", () => ({
  listen: (name: string, handler: Handler) => {
    if (name === "documents-changed") handlers.push(handler);
    return Promise.resolve(() => {
      handlers = handlers.filter((h) => h !== handler);
    });
  },
}));

import { useKnownDocuments } from "./useKnownDocuments";
import {
  documentsPublished,
  isOwnerAvailable,
  ownerLabelOf,
  resetOwnerAvailability,
} from "../state/ownerAvailability";
import { resetLogBufferForTest } from "../logging";

const A = "doc-aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const B = "doc-bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const target = (documentId: string) => ({ kind: "document", documentId }) as const;
const doc = (id: string, name: string, status: DocumentEntry["status"] = "available"): DocumentEntry => ({
  id,
  name,
  path: `/r/${name}`,
  format: "markdown",
  status,
  revision: status === "available" ? "r1" : undefined,
});

let listed: () => Promise<DocumentsSnapshot>;

beforeEach(() => {
  resetLogBufferForTest();
  resetOwnerAvailability();
  handlers = [];
  listed = async () => ({ sources: [], documents: [doc(A, "notes.md")] });
  invokeMock.mockReset();
  invokeMock.mockImplementation(async (cmd: string) => {
    if (cmd === "append_log_records") return undefined;
    if (cmd === "list_documents") return listed();
    return Promise.reject(new Error(`unexpected ${cmd}`));
  });
});
afterEach(() => {
  cleanup();
  resetLogBufferForTest();
});

describe("useKnownDocuments (CMP-FR-27, CVP-FR-YITW)", () => {
  it("CMP-FR-27: publishes the listed documents for the open project", async () => {
    renderHook(() => useKnownDocuments("/p"));
    await waitFor(() => expect(ownerLabelOf(target(A))).toBe("notes.md"));
    expect(invokeMock.mock.calls.filter((c) => c[0] === "list_documents")).toHaveLength(1);
  });

  it("CMP-FR-27: with no project it lists nothing and publishes nothing", async () => {
    renderHook(() => useKnownDocuments(null));
    await act(async () => {});
    expect(invokeMock.mock.calls.filter((c) => c[0] === "list_documents")).toHaveLength(0);
    expect(documentsPublished()).toBe(false);
  });

  it("CVP-FR-YITW: a change of the collection updates the facts", async () => {
    renderHook(() => useKnownDocuments("/p"));
    await waitFor(() => expect(ownerLabelOf(target(A))).toBe("notes.md"));
    await waitFor(() => expect(handlers).toHaveLength(1));
    act(() => handlers[0]({ payload: { sources: [], documents: [doc(A, "notes.md", "unavailable"), doc(B, "b.md")] } }));
    expect(isOwnerAvailable(target(A))).toBe(false);
    expect(ownerLabelOf(target(B))).toBe("b.md");
  });

  it("CVP-FR-YITW: a failed list publishes nothing, so every document owner stays available", async () => {
    listed = async () => Promise.reject("store_unavailable");
    renderHook(() => useKnownDocuments("/p"));
    await waitFor(() =>
      expect(invokeMock.mock.calls.filter((c) => c[0] === "list_documents")).toHaveLength(1),
    );
    await act(async () => {});
    expect(documentsPublished()).toBe(false);
    expect(isOwnerAvailable(target(B))).toBe(true);
  });

  it("CVP-FR-YITW: a teardown of the owner facts while the project stays open publishes the last list again", async () => {
    renderHook(() => useKnownDocuments("/p"));
    await waitFor(() => expect(ownerLabelOf(target(A))).toBe("notes.md"));
    act(() => resetOwnerAvailability());
    expect(ownerLabelOf(target(A))).toBe("notes.md");
    expect(isOwnerAvailable(target(B))).toBe(false);
  });

  it("CVP-FR-YITW: an event that comes before the list answers is kept over the list", async () => {
    let answer: (s: DocumentsSnapshot) => void = () => {};
    listed = () => new Promise((resolve) => (answer = resolve));
    renderHook(() => useKnownDocuments("/p"));
    await waitFor(() => expect(handlers).toHaveLength(1));
    act(() => handlers[0]({ payload: { sources: [], documents: [doc(B, "b.md")] } }));
    await act(async () => answer({ sources: [], documents: [doc(A, "notes.md")] }));
    expect(ownerLabelOf(target(B))).toBe("b.md");
    expect(isOwnerAvailable(target(A))).toBe(false);
  });

  it("CVP-FR-YITW: after unmount, the event is no longer followed", async () => {
    const view = renderHook(() => useKnownDocuments("/p"));
    await waitFor(() => expect(handlers).toHaveLength(1));
    view.unmount();
    await waitFor(() => expect(handlers).toHaveLength(0));
  });
});
