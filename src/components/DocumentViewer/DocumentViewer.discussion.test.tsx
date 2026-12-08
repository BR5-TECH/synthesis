// The discussions of a Document tab (`DTV-document-text-viewer.md`
// DTV-FR-JPNW, DTV-FR-GAEL, DTV-FR-ELRU, DTV-FR-RFEC; `CVP-conversation-
// presentation.md` CVP-FR-YITW): the column beside the document, a comment on
// a passage, the marks, and the passages that moved.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { requestDocumentDiscussion } from "../../state/documentRoutes";
import { forgetDocumentSessions } from "../../state/documentReader";
import { DocumentTextViewer } from ".";
import { movedFragments } from "./DocumentDiscussion";
import {
  ID,
  backend,
  documentText,
  emitDocuments,
  entry,
  invokeMock,
  readReturns,
  resetFixtures,
} from "./viewerFixtures";
import { resetReaderStores } from "./viewerStores";
import type { Discussion, Participant } from "../../types";

vi.mock("mermaid", async () => (await import("../../test/mermaidMock")).mermaidModule);
vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("./viewerFixtures")).invokeMock,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("./viewerFixtures")).listenMock,
}));
vi.mock("../../logging", async () => (await import("./viewerFixtures")).loggingMock);

const ME = { kind: "human", login: "me" } as Participant;
/** `# Title\n\n` is 9 characters, so `body` is [9, 13) and `text` is [14, 18). */
const TEXT = "# Title\n\nbody text here\n";
const OWNER = { kind: "document", documentId: ID } as const;

function thread(id: string, fragment?: { quote: string; start: number }): Discussion {
  return {
    id,
    target: OWNER,
    fragmentTarget: fragment
      ? {
          owner: OWNER,
          path: ID,
          start: fragment.start,
          end: fragment.start + fragment.quote.length,
          quote: fragment.quote,
        }
      : null,
    comments: [
      {
        id: `${id}-c0`,
        author: ME,
        body: fragment ? `about ${fragment.quote}` : "about the document",
        quotes: [],
        attachments: [],
        createdAt: "2026-02-01T00:00:00Z",
      },
    ],
    resolved: false,
    createdAt: "2026-02-01T00:00:00Z",
    updatedAt: "2026-02-01T00:00:00Z",
  } as Discussion;
}

const callsTo = (cmd: string) =>
  invokeMock.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1]);

const selectionHosts: HTMLElement[] = [];
/**
 * A jsdom contenteditable gives ProseMirror no real selection, so the
 * selection is parked in a node of its own, and the surface reads it through
 * `window.getSelection()`, which is the part under test.
 */
function selectInDocument(text: string) {
  const host = document.createElement("div");
  host.textContent = text;
  document.body.appendChild(host);
  selectionHosts.push(host);
  const range = document.createRange();
  range.selectNodeContents(host);
  const sel = window.getSelection()!;
  sel.removeAllRanges();
  sel.addRange(range);
  fireEvent.mouseUp(screen.getByLabelText("artifact body"));
}

beforeEach(() => {
  resetFixtures();
  resetReaderStores();
});
afterEach(() => {
  window.getSelection()?.removeAllRanges();
  while (selectionHosts.length) selectionHosts.pop()!.remove();
  cleanup();
});

async function mount(text = TEXT, revision = "r1") {
  readReturns(documentText(text, "markdown", revision));
  const view = render(<DocumentTextViewer documentId={ID} />);
  await screen.findByRole("heading", { name: "Title" });
  const column = await screen.findByTestId("document-discussion");
  return { view, column };
}

describe("DTV-FR-JPNW: the discussion column", () => {
  it("DTV-FR-JPNW, DDS-FR-PCJN: the column stands beside the document and reads the discussions of the document", async () => {
    backend.discussions = [thread("disc-1")];
    const { column } = await mount();
    expect(await within(column).findByTestId("comment-thread-disc-1")).toBeInTheDocument();
    expect(within(column).getByText("about the document")).toBeInTheDocument();
    expect(callsTo("list_discussions")[0]).toMatchObject({ target: OWNER });
    expect(screen.getByRole("separator", { name: /Resize the document and discussion/ })).toBeInTheDocument();
  });

  it("DTV-FR-JPNW: the hide control in the toolbar hides the column and shows it again", async () => {
    await mount();
    const toggle = screen.getByTestId("editor-discussion-toggle");
    expect(toggle).toHaveAttribute("aria-pressed", "true");
    await userEvent.click(toggle);
    await waitFor(() =>
      expect(screen.getByTestId("document-discussion-split")).toHaveAttribute("data-discussion", "hidden"),
    );
    expect(screen.getByTestId("editor-discussion-toggle")).toHaveAttribute("aria-pressed", "false");
    await userEvent.click(screen.getByTestId("editor-discussion-toggle"));
    await waitFor(() =>
      expect(screen.getByTestId("document-discussion-split")).toHaveAttribute("data-discussion", "shown"),
    );
  });

  it("CVP-FR-YITW, DTV-FR-JPNW: a revealed discussion is selected when the tab mounts", async () => {
    backend.discussions = [thread("disc-1"), thread("disc-2", { quote: "text", start: 14 })];
    requestDocumentDiscussion(ID, "disc-2");
    const { column } = await mount();
    const card = await within(column).findByTestId("comment-thread-disc-2");
    expect(card).toHaveAttribute("data-discussion-owner", "column");
  });

  it("CVP-FR-YITW, DTV-FR-JPNW: a reveal while the tab is open selects the discussion at once", async () => {
    backend.discussions = [thread("disc-1"), thread("disc-2", { quote: "text", start: 14 })];
    const { column } = await mount();
    await within(column).findByTestId("comment-thread-disc-1");
    act(() => requestDocumentDiscussion(ID, "disc-2"));
    const card = await within(column).findByTestId("comment-thread-disc-2");
    expect(card).toHaveAttribute("data-discussion-owner", "column");
  });
});

describe("DTV-FR-GAEL: a comment on a passage", () => {
  it("DTV-FR-GAEL: a selection in the rich view offers Comment, and posting opens a fragment discussion of the document", async () => {
    const { column } = await mount();
    selectInDocument("body");
    await userEvent.click(await screen.findByRole("button", { name: "Comment on selection" }));
    expect(within(column).getByTestId("discussion-opening-fragment")).toHaveTextContent("body");
    const field = within(column).getByRole("textbox", { name: /^Discuss/ });
    fireEvent.change(field, { target: { value: "is this right?" } });
    fireEvent.keyDown(field, { key: "Enter", ctrlKey: true });

    await waitFor(() => expect(callsTo("open_discussion")).toHaveLength(1));
    expect(callsTo("open_discussion")[0]).toMatchObject({
      target: OWNER,
      fragmentTarget: { owner: OWNER, path: ID, start: 9, end: 13, quote: "body" },
      body: "is this right?",
    });
  });

  it("DTV-FR-GAEL: a selection in the source view offers Comment on the same range", async () => {
    const { column } = await mount();
    fireEvent.click(screen.getByTestId("editor-mode-toggle"));
    const source = screen.getByRole("textbox", { name: "Markdown source" }) as HTMLTextAreaElement;
    act(() => {
      source.focus();
      source.setSelectionRange(14, 18);
    });
    fireEvent.mouseUp(source);
    await userEvent.click(await screen.findByRole("button", { name: "Comment on selection" }));
    expect(within(column).getByTestId("discussion-opening-fragment")).toHaveTextContent("text");
    const field = within(column).getByRole("textbox", { name: /^Discuss/ });
    fireEvent.change(field, { target: { value: "why?" } });
    fireEvent.keyDown(field, { key: "Enter", ctrlKey: true });
    await waitFor(() => expect(callsTo("open_discussion")).toHaveLength(1));
    expect(callsTo("open_discussion")[0]).toMatchObject({
      fragmentTarget: { owner: OWNER, path: ID, start: 14, end: 18, quote: "text" },
    });
    expect(source.value).toBe(TEXT);
  });
});

describe("DTV-FR-ELRU: the marks", () => {
  it("DTV-FR-ELRU: a fragment discussion marks its passage, and activating the mark selects it in the column", async () => {
    backend.discussions = [thread("disc-1"), thread("disc-2", { quote: "text", start: 14 })];
    const { column } = await mount();
    await within(column).findByTestId("comment-thread-disc-1");
    const mark = await waitFor(() => {
      const found = document.querySelector<HTMLElement>('[data-comment-thread="disc-2"]');
      expect(found).not.toBeNull();
      return found!;
    });
    expect(mark).toHaveTextContent("text");
    await act(async () => {
      fireEvent.click(mark);
    });
    const card = await within(column).findByTestId("comment-thread-disc-2");
    expect(card).toHaveAttribute("data-discussion-owner", "column");
  });

  it("DTV-FR-ELRU, CMT-FR-XHBO: in the source view a click on a marked passage selects its discussion", async () => {
    backend.discussions = [thread("disc-1"), thread("disc-2", { quote: "text", start: 14 })];
    const { column } = await mount();
    await within(column).findByTestId("comment-thread-disc-1");
    fireEvent.click(screen.getByTestId("editor-mode-toggle"));
    const source = screen.getByRole("textbox", { name: "Markdown source" }) as HTMLTextAreaElement;
    await waitFor(() =>
      expect(screen.getByTestId("source-highlight").querySelector('[data-comment-thread="disc-2"]')).not.toBeNull(),
    );
    act(() => {
      source.focus();
      source.setSelectionRange(15, 15);
    });
    await act(async () => {
      fireEvent.click(source);
    });
    const card = await within(column).findByTestId("comment-thread-disc-2");
    expect(card).toHaveAttribute("data-discussion-owner", "column");
  });

  it("DTV-FR-ELRU, CMT-FR-XHBO: the source view marks the passage too", async () => {
    backend.discussions = [thread("disc-2", { quote: "text", start: 14 })];
    await mount();
    fireEvent.click(screen.getByTestId("editor-mode-toggle"));
    const layer = await screen.findByTestId("source-highlight");
    await waitFor(() =>
      expect(layer.querySelector('[data-comment-thread="disc-2"]')).toHaveTextContent("text"),
    );
  });

  it("DTV-FR-ELRU, CMT-FR-28: the marks of the rich view come back after the source view", async () => {
    backend.discussions = [thread("disc-2", { quote: "text", start: 14 })];
    await mount();
    const richMark = () =>
      document.querySelector('.ProseMirror [data-comment-thread="disc-2"]');
    await waitFor(() => expect(richMark()).not.toBeNull());
    fireEvent.click(screen.getByTestId("editor-mode-toggle"));
    await screen.findByTestId("source-highlight");
    fireEvent.click(screen.getByTestId("editor-mode-toggle"));
    await waitFor(() => expect(richMark()).toHaveTextContent("text"));
  });
});

describe("DTV-FR-RFEC: a passage that moved", () => {
  it("DTV-FR-RFEC, CMT-FR-XHBO: a fragment found at another place is recorded there, one time for the revision", async () => {
    backend.discussions = [thread("disc-2", { quote: "text", start: 3 })];
    const { view, column } = await mount();
    await waitFor(() => expect(callsTo("reanchor_discussion_fragment")).toHaveLength(1));
    expect(callsTo("reanchor_discussion_fragment")[0]).toMatchObject({
      discussionId: "disc-2",
      fragmentTarget: { start: 14, end: 18, quote: "text", path: ID },
    });
    // A new discussion changes the list the column holds at the same
    // revision. The moved fragment is not recorded a second time.
    selectInDocument("body");
    await userEvent.click(await screen.findByRole("button", { name: "Comment on selection" }));
    const field = within(column).getByRole("textbox", { name: /^Discuss/ });
    fireEvent.change(field, { target: { value: "new" } });
    fireEvent.keyDown(field, { key: "Enter", ctrlKey: true });
    await waitFor(() => expect(callsTo("open_discussion")).toHaveLength(1));
    await within(column).findByTestId("comment-thread-t-2");
    expect(callsTo("reanchor_discussion_fragment")).toHaveLength(1);
    view.unmount();
    forgetDocumentSessions(new Set());
  });

  it("DTV-FR-RFEC: a passage that moves in a new revision is recorded at its new range, one time for that revision", async () => {
    backend.discussions = [thread("disc-2", { quote: "text", start: 14 })];
    await mount();
    await screen.findByTestId("comment-thread-disc-2");
    expect(callsTo("reanchor_discussion_fragment")).toHaveLength(0);

    readReturns(documentText("# Title\n\nNew line.\n\nbody text here\n", "markdown", "r2"));
    await emitDocuments([entry({ revision: "r2" })]);
    await waitFor(() => expect(callsTo("reanchor_discussion_fragment")).toHaveLength(1));
    expect(callsTo("reanchor_discussion_fragment")[0]).toMatchObject({
      discussionId: "disc-2",
      fragmentTarget: { start: 25, end: 29, quote: "text" },
    });
    await emitDocuments([entry({ revision: "r2" })]);
    readReturns(documentText("# Title\n\ntext body here\n", "markdown", "r3"));
    await emitDocuments([entry({ revision: "r3" })]);
    await waitFor(() => expect(callsTo("reanchor_discussion_fragment")).toHaveLength(2));
    expect(callsTo("reanchor_discussion_fragment")[1]).toMatchObject({
      fragmentTarget: { start: 9, end: 13, quote: "text" },
    });
  });

  it("CMT-FR-19, DTV-FR-RFEC: a fragment whose quote is not in the text is orphaned, marks nothing, and is not recorded", async () => {
    backend.discussions = [thread("disc-3", { quote: "a sentence that is gone", start: 0 })];
    await mount();
    const card = await screen.findByTestId("comment-thread-disc-3");
    expect(card).toHaveAttribute("data-availability", "orphaned");
    expect(document.querySelector('[data-comment-thread="disc-3"]')).toBeNull();
    expect(callsTo("reanchor_discussion_fragment")).toHaveLength(0);
  });

  it("DTV-FR-RFEC: movedFragments leaves out a fragment in place, an orphan, and another document's fragment", () => {
    const inPlace = thread("a", { quote: "body", start: 9 });
    const moved = thread("b", { quote: "here", start: 0 });
    const orphan = thread("c", { quote: "gone", start: 0 });
    const other = {
      ...thread("d", { quote: "text", start: 0 }),
      fragmentTarget: { ...thread("d", { quote: "text", start: 0 }).fragmentTarget!, path: "doc-other" },
    } as Discussion;
    const out = movedFragments([inPlace, moved, orphan, other, thread("e")], ID, TEXT);
    expect(out.map((m) => [m.discussion.id, m.start, m.end])).toEqual([["b", 19, 23]]);
  });
});
