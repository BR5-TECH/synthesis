/**
 * `EDT-editor.md` EDT-FR-QHVR, EDT-FR-NXUD and `ESH-editor-source-files.md`
 * ESH-FR-ZCKP, ESH-FR-RKHL: a Gherkin fence in an Editor tab.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import type { Editor as TiptapEditor } from "@tiptap/react";

vi.mock("mermaid", async () => (await import("../test/mermaidMock")).mermaidModule);

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
}));

import { Editor } from "./Editor";
import { EditSessionStore } from "../state/editSessions";
import { resetLogBufferForTest } from "../logging";
import { getMarkdown } from "./markdownFidelity";

const BODY = "# Title\n\n```gherkin\nScenario: Pay\n  // a note\n  Given a cart\n  Then it is paid\n```\n\nAfter the fence.\n";

interface Backend {
  saves: string[];
}

/** A strict backend: it answers what the Editor asks for and rejects the rest. */
function wireBackend(): Backend {
  const backend: Backend = { saves: [] };
  invokeMock.mockImplementation(async (cmd: string, args: unknown) => {
    if (cmd === "load_artifact_contents_by_id") return { body: BODY, checksum: "ck1" };
    if (cmd === "save_artifact_contents") {
      backend.saves.push((args as { body: string }).body);
      return { checksum: `ck-saved-${backend.saves.length}` };
    }
    if (cmd === "append_log_records") return undefined;
    throw new Error(`unexpected invoke ${cmd}`);
  });
  return backend;
}

let sessions: EditSessionStore;

const pmEl = () => document.querySelector(".ProseMirror") as HTMLElement;
const tiptap = () => (pmEl() as unknown as { editor: TiptapEditor }).editor;
const fence = () => pmEl().querySelector("pre") as HTMLElement;
const steps = () => Array.from(fence().querySelectorAll(".hl--gherkin-step")).map((el) => el.textContent);
const pressUndo = () => fireEvent.keyDown(pmEl(), { key: "z", metaKey: true });

async function mount() {
  render(<Editor artifactId="a.md" artifactName="a.md" sessions={sessions} />);
  await waitFor(() => expect(document.querySelector('pre[data-highlight="gherkin"]')).not.toBeNull());
}

async function saveNow() {
  await act(async () => {
    await sessions.flush("a.md", { force: true });
  });
}

/** Type after `needle` in the fence, as one ordinary WYSIWYG edit. */
function typeAfter(needle: string, text: string) {
  const ed = tiptap();
  let at = -1;
  ed.state.doc.descendants((node, pos) => {
    if (node.type.name === "codeBlock") at = pos + 1 + node.textContent.indexOf(needle) + needle.length;
  });
  act(() => {
    ed.view.dispatch(ed.state.tr.insertText(text, at));
  });
}

beforeEach(() => {
  invokeMock.mockReset();
  resetLogBufferForTest();
  sessions = new EditSessionStore();
});

afterEach(() => {
  cleanup();
});

describe("a Gherkin fence in an Editor tab", () => {
  it("EDT-FR-QHVR, EDT-FR-NXUD: the fence is highlighted, the tab stays clean, and a save writes the loaded bytes", async () => {
    const backend = wireBackend();
    await mount();
    expect(steps()).toEqual(["Given", "Then"]);
    expect(fence().querySelector(".hl--gherkin-comment")?.textContent).toBe("  // a note");
    expect(screen.queryByText("● unsaved")).not.toBeInTheDocument();
    await saveNow();
    expect(backend.saves).toEqual([BODY]);
  });

  it("EDT-FR-NXUD: an edit is one undo step, and the highlighting follows the undo", async () => {
    wireBackend();
    await mount();
    typeAfter("Then it is paid", "\n  And a receipt");
    await screen.findByText("● unsaved");
    expect(steps()).toEqual(["Given", "Then", "And"]);

    pressUndo();
    expect(tiptap().getText()).not.toContain("And a receipt");
    expect(steps()).toEqual(["Given", "Then"]);
    // One undo took the edit back; a second has nothing left to take.
    pressUndo();
    expect(getMarkdown(tiptap()) + "\n").toBe(BODY);
    expect(steps()).toEqual(["Given", "Then"]);
  });

  it("EDT-FR-NXUD: an edit in the fence is saved as a plain fence", async () => {
    const backend = wireBackend();
    await mount();
    typeAfter("Given a cart", " with two items");
    await screen.findByText("● unsaved");
    await saveNow();
    const saved = backend.saves[backend.saves.length - 1];
    expect(saved).toContain("```gherkin\nScenario: Pay\n  // a note\n  Given a cart with two items\n  Then it is paid\n```");
    expect(saved).not.toContain("hl--");
    expect(saved).not.toContain("data-highlight");
  });

  it("EDT-FR-NXUD, ESH-FR-ZCKP, ESH-FR-RKHL: the raw-text surface shows the fence as plain text; back in WYSIWYG it is highlighted", async () => {
    wireBackend();
    await mount();
    fireEvent.click(screen.getByRole("button", { name: "Edit as Markdown source" }));
    const source = (await screen.findByLabelText("Markdown source")) as HTMLTextAreaElement;
    expect(source.value).toContain("```gherkin\nScenario: Pay\n  // a note\n  Given a cart\n  Then it is paid\n```");
    const surface = source.closest(".editor__source-wrap");
    expect(surface).not.toBeNull();
    expect(surface!.querySelector("[class*='hl--']")).toBeNull();

    fireEvent.click(screen.getByRole("button", { name: "Edit as rich text" }));
    await waitFor(() => expect(document.querySelector('pre[data-highlight="gherkin"]')).not.toBeNull());
    expect(steps()).toEqual(["Given", "Then"]);
  });

  it("EDT-FR-NXUD: a reload of the file highlights the fence again", async () => {
    wireBackend();
    await mount();
    cleanup();
    // A new store holds no retained session, so the file is loaded again.
    sessions = new EditSessionStore();
    await mount();
    const loads = invokeMock.mock.calls.filter(([cmd]) => cmd === "load_artifact_contents_by_id");
    expect(loads).toHaveLength(2);
    expect(steps()).toEqual(["Given", "Then"]);
  });
});
