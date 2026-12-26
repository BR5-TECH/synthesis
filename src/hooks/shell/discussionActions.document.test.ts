/**
 * The reveal of a document discussion (`CVP-conversation-presentation.md`
 * CVP-FR-YITW and CVP-FR-54, `CMP-comments-panel.md` CMP-FR-10,
 * `DTV-document-text-viewer.md` DTV-FR-JPNW).
 */
import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string) =>
    cmd === "append_log_records" ? Promise.resolve() : Promise.reject(new Error(`unexpected command ${cmd}`)),
}));
vi.mock("../../logging", () => ({
  logDebug: vi.fn(),
  logInfo: vi.fn(),
  logWarn: vi.fn(),
  logError: vi.fn(),
}));

import { resetDiscussionFocus } from "../../state/discussionFocus";
import {
  discussionColumnState,
  documentColumn,
  resetDiscussionColumns,
  setColumnHidden,
} from "../../state/discussionColumn";
import {
  configureDocumentRoutes,
  resetDocumentRoutes,
  takeDocumentDiscussion,
} from "../../state/documentRoutes";
import type { EditSessionStore } from "../../state/editSessions";
import { publishKnownDocuments, resetOwnerAvailability } from "../../state/ownerAvailability";
import { SpecMapSessionStore } from "../../state/specMap/session";
import { discussionTargetKey } from "../../types/comments";
import type { Tab } from "../../types";
import { createDiscussionActions } from "./discussionActions";

const ID = "doc-0123456789abcdef0123456789abcdef";
const TARGET = { kind: "document", documentId: ID } as const;

let setTabs = vi.fn<(update: unknown) => void>();
let openById = vi.fn<(documentId: string) => void>();

function shell() {
  setTabs = vi.fn<(update: unknown) => void>();
  return createDiscussionActions({
    tabsRef: { current: [] as Tab[] },
    setTabs,
    setActiveTab: vi.fn(),
    activateTab: vi.fn(),
    openArtifact: vi.fn(),
    openDraft: vi.fn(),
    openMap: vi.fn(),
    specMap: new SpecMapSessionStore(),
    sessions: { update: vi.fn() } as unknown as EditSessionStore,
    goHome: vi.fn(),
    setFocusThread: vi.fn(),
  });
}

beforeEach(() => {
  resetDiscussionFocus();
  resetDiscussionColumns();
  resetDocumentRoutes();
  resetOwnerAvailability();
  openById = vi.fn<(documentId: string) => void>();
  configureDocumentRoutes({ open: vi.fn(), openById });
});

describe("a reveal of a document discussion (CVP-FR-YITW, CMP-FR-10)", () => {
  it("CVP-FR-YITW, CVP-FR-54, CMP-FR-10, DTV-FR-JPNW: opens the Document tab, shows its column, and asks it to select the discussion", () => {
    setColumnHidden(documentColumn(ID), true);
    const outcome = shell().revealDiscussion({
      discussionId: "t2",
      target: TARGET,
      fragmentTarget: { owner: TARGET, path: ID, start: 0, end: 4, quote: "body" },
      ownerLabel: "notes.md",
      subject: "body",
    });
    expect(outcome).toBe("owner");
    expect(openById).toHaveBeenCalledWith(ID);
    expect(discussionColumnState(documentColumn(ID)).hidden).toBe(false);
    expect(takeDocumentDiscussion(ID)).toBe("t2");
    // CVP-FR-54: a document discussion opens no conversation tab.
    expect(setTabs).not.toHaveBeenCalled();
  });

  it("CVP-FR-YITW: a whole-document discussion goes to the column too", () => {
    const outcome = shell().revealDiscussion({
      discussionId: "t1",
      target: TARGET,
      fragmentTarget: null,
      ownerLabel: "notes.md",
      subject: "Discussion",
    });
    expect(outcome).toBe("owner");
    expect(openById).toHaveBeenCalledTimes(1);
    expect(takeDocumentDiscussion(ID)).toBe("t1");
  });

  it("CVP-FR-YITW: a document that left the collection opens the conversation tab, not the Document tab", () => {
    publishKnownDocuments([]);
    const outcome = shell().revealDiscussion({
      discussionId: "t3",
      target: TARGET,
      fragmentTarget: null,
      ownerLabel: "notes.md",
      subject: "Discussion",
    });
    expect(outcome).toBe("tab");
    expect(openById).not.toHaveBeenCalled();
    expect(takeDocumentDiscussion(ID)).toBeNull();
    expect(setTabs).toHaveBeenCalled();
  });
});

describe("the key of a document target (CVP-FR-FXAN)", () => {
  it("CVP-FR-FXAN: is the kind and the document id", () => {
    expect(discussionTargetKey(TARGET)).toBe(`document:${ID}`);
  });
});
