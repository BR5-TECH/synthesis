import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, screen, waitFor } from "@testing-library/react";
import type { Editor } from "@tiptap/react";

import { resetRunPrintersForTest } from "./DiffRichTarget";
import { sealBurst } from "../state/editHistory";
import { resetDiffModes } from "../state/diffModes";
import { resetAppPreferencesCache } from "../state/appPreferences";
import {
  makeWireBackend,
  renderDiff,
  revs,
  richBlockEl,
  target,
} from "../test/diffViewFixtures";

const invokeMock = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => vi.fn()),
}));

const wireBackend = makeWireBackend(invokeMock);

beforeEach(() => {
  invokeMock.mockReset();
  resetDiffModes();
  resetAppPreferencesCache();
  resetRunPrintersForTest();
  wireBackend();
});

afterEach(cleanup);

/** The editor behind a live run's surface. Tiptap hangs it off its own DOM. */
function editorOf(surface: HTMLElement): Editor {
  const editor = (surface as unknown as { editor?: Editor }).editor;
  if (!editor) throw new Error("the surface carries no editor");
  return editor;
}

/** The live surface of the one run on screen, with the caret in it. */
async function focusedSurface(): Promise<HTMLElement> {
  const surface = document.querySelector<HTMLElement>(
    ".diff-run[data-editing] .ProseMirror",
  )!;
  expect(surface).not.toBeNull();
  await act(async () => {
    fireEvent.focusIn(surface);
  });
  return surface;
}

/** Put the caret at the end of the text of the paragraph that reads `text`. */
function caretAtEndOf(editor: Editor, text: string) {
  let at = -1;
  editor.state.doc.descendants((node, pos) => {
    if (node.type.name === "paragraph" && node.textContent === text) {
      at = pos + node.nodeSize - 1;
    }
    return at < 0;
  });
  expect(at, `paragraph ${JSON.stringify(text)}`).toBeGreaterThan(0);
  editor.commands.setTextSelection(at);
}

/** The marked units of the live runs, as `[text, mark]`, in document order. */
const runMarks = () =>
  Array.from(document.querySelectorAll<HTMLElement>(".diff-run [data-mark]")).map(
    (el) => [el.textContent ?? "", el.getAttribute("data-mark")],
  );

describe("the rich marking keeps up with the author's edits (DFV-FR-56)", () => {
  it("DFV-FR-56: a marked block that Enter splits keeps its marking on both parts", async () => {
    const OLD = "first\n";
    const NEW = "first\n\nadded block\n";
    wireBackend({
      revisions: revs(OLD, NEW),
      prefs: { diffRenderingMode: "rich", diffVisualizationMode: "final" },
    });
    renderDiff(target("notes.md"));
    await screen.findByTestId("diff-rich-final");
    await waitFor(() =>
      expect(richBlockEl("added block")).toHaveAttribute("data-mark", "added"),
    );
    const surface = await focusedSurface();
    const editor = editorOf(surface);

    await act(async () => {
      caretAtEndOf(editor, "added block");
      fireEvent.keyDown(surface, { key: "Enter" });
      editor.commands.insertContent("more");
    });

    // The caret is still in the run, so the comparison has not been derived
    // again: the marking is the one the edit carried.
    expect(runMarks()).toEqual([
      ["first", "none"],
      ["added block", "added"],
      ["more", "added"],
    ]);
    // The two parts are adjacent marked blocks, so the first paints the gap
    // down to the second (DFV-FR-BNDX).
    expect(richBlockEl("added block")).toHaveAttribute("data-join", "true");
    expect(richBlockEl("more")).toHaveAttribute("data-glyph", "+");
  });

  it("DFV-FR-56: a join of a marked block and an unmarked one keeps the upper block's marking", async () => {
    const OLD = "first\n\nsecond\n";
    const NEW = "first edited\n\nsecond\n";
    wireBackend({
      revisions: revs(OLD, NEW),
      prefs: { diffRenderingMode: "rich", diffVisualizationMode: "final" },
    });
    renderDiff(target("notes.md"));
    await screen.findByTestId("diff-rich-final");
    const surface = await focusedSurface();
    const editor = editorOf(surface);

    await act(async () => {
      // The start of "second": Backspace joins it to the block above.
      caretAtEndOf(editor, "first edited");
      editor.commands.setTextSelection(editor.state.selection.from + 2);
      editor.commands.joinBackward();
    });

    expect(runMarks()).toEqual([["first editedsecond", "added"]]);
  });

  it("DFV-FR-56: every undo step that replaces the target keeps the marking on screen", async () => {
    const OLD = "# Title\n\nbefore\n";
    const NEW = "# Title\n\nafter\n";
    wireBackend({
      revisions: revs(OLD, NEW),
      prefs: { diffRenderingMode: "rich", diffVisualizationMode: "final" },
    });
    const { sessions } = renderDiff(target("notes.md"));
    await screen.findByTestId("diff-rich-final");
    await waitFor(() =>
      expect(richBlockEl("after")).toHaveAttribute("data-mark", "added"),
    );
    const surface = await focusedSurface();
    const editor = editorOf(surface);
    const history = sessions.get("notes.md")!.history;

    // Three separate edits that keep the block marked as added, so the
    // marking the comparison gives after each undo is the same as before it.
    for (const word of [" one", " two", " three"]) {
      await act(async () => {
        caretAtEndOf(editor, editor.state.doc.lastChild!.textContent);
        editor.commands.insertContent(word);
        sealBurst(history);
      });
    }
    await waitFor(() =>
      expect(richBlockEl("after one two three")).toHaveAttribute("data-mark", "added"),
    );

    // "At once": each step is asserted as soon as it is flushed, with no wait
    // that a later re-derivation could hide a lost marking behind.
    for (const expected of ["after one two", "after one", "after"]) {
      await act(async () => {
        fireEvent.keyDown(surface, { key: "z", metaKey: true });
      });
      expect(richBlockEl(expected)).toHaveAttribute("data-mark", "added");
      expect(richBlockEl(expected)).toHaveAttribute("data-glyph", "+");
      expect(richBlockEl("Title")).toHaveAttribute("data-mark", "none");
    }
    expect(sessions.get("notes.md")?.buffer).toBe(NEW);

    await act(async () => {
      fireEvent.keyDown(surface, { key: "z", metaKey: true, shiftKey: true });
    });
    expect(richBlockEl("after one")).toHaveAttribute("data-mark", "added");
    expect(richBlockEl("after one")).toHaveAttribute("data-glyph", "+");
  });
});

describe("the marking of the parts of an edited block (DFV-FR-56)", () => {
  const renderFinal = async (OLD: string, NEW: string, marked: string) => {
    wireBackend({
      revisions: revs(OLD, NEW),
      prefs: { diffRenderingMode: "rich", diffVisualizationMode: "final" },
    });
    renderDiff(target("notes.md"));
    await screen.findByTestId("diff-rich-final");
    await waitFor(() => expect(richBlockEl(marked)).toHaveAttribute("data-mark", "added"));
    const surface = await focusedSurface();
    return { surface, editor: editorOf(surface) };
  };

  it("DFV-FR-56, DFV-FR-19: Enter in the middle of a marked block keeps both parts and their word marking", async () => {
    const { surface, editor } = await renderFinal(
      "first\n\nsecond\n",
      "first\n\nsecond edited\n",
      "second edited",
    );
    await act(async () => {
      caretAtEndOf(editor, "second edited");
      editor.commands.setTextSelection(editor.state.selection.from - " edited".length);
      fireEvent.keyDown(surface, { key: "Enter" });
    });

    expect(runMarks()).toEqual([
      ["first", "none"],
      ["second", "added"],
      [" edited", "added"],
    ]);
    expect(richBlockEl("second")).toHaveAttribute("data-join", "true");
    expect(richBlockEl("edited")).toHaveAttribute("data-glyph", "+");
    // The word marking maps with its text into the second part.
    expect(richBlockEl("edited")?.querySelector("mark.diff-word")?.textContent).toBe(
      " edited",
    );
  });

  it("DFV-FR-56: a heading split by Enter keeps its kind, and the new part takes the paragraph's", async () => {
    const { surface, editor } = await renderFinal("keep\n", "# New title\n\nkeep\n", "New title");
    await act(async () => {
      let end = -1;
      editor.state.doc.descendants((node, pos) => {
        if (node.type.name === "heading") end = pos + node.nodeSize - 1;
        return end < 0;
      });
      editor.commands.setTextSelection(end);
      fireEvent.keyDown(surface, { key: "Enter" });
      editor.commands.insertContent("text");
    });

    expect(richBlockEl("New title")).toHaveAttribute("data-kind", "heading");
    expect(richBlockEl("text")).toHaveAttribute("data-kind", "paragraph");
    expect(richBlockEl("text")).toHaveAttribute("data-mark", "added");
  });

  it("DFV-FR-56, DFV-FR-BNDX: a block inserted between two marked blocks breaks their join", async () => {
    const { editor } = await renderFinal("keep\n", "keep\n\none new\n\ntwo new\n", "two new");
    expect(richBlockEl("one new")).toHaveAttribute("data-join", "true");
    await act(async () => {
      let end = -1;
      editor.state.doc.descendants((node, pos) => {
        if (node.textContent === "one new") end = pos + node.nodeSize;
        return end < 0;
      });
      editor.commands.insertContentAt(end, {
        type: "paragraph",
        content: [{ type: "text", text: "between" }],
      });
    });

    expect(richBlockEl("one new")).not.toHaveAttribute("data-join");
    expect(richBlockEl("between")).toHaveAttribute("data-mark", "none");
    expect(richBlockEl("two new")).toHaveAttribute("data-mark", "added");
    expect(document.querySelector(".diff-run [data-mark='added'][data-join]")).toBeNull();
  });

  it("DFV-FR-56, DFV-FR-43: the comparison replaces the carried marking once the caret leaves", async () => {
    const { surface, editor } = await renderFinal("keep\n", "keep\n\nadded\n", "added");
    await act(async () => {
      caretAtEndOf(editor, "keep");
      fireEvent.keyDown(surface, { key: "Enter" });
      editor.commands.insertContent("fresh");
    });
    // Held: the new part carries the marking of the block it came from.
    expect(richBlockEl("fresh")).toHaveAttribute("data-mark", "none");

    await act(async () => {
      fireEvent.focusOut(surface);
    });
    await waitFor(() => expect(richBlockEl("fresh")).toHaveAttribute("data-mark", "added"));
    expect(richBlockEl("fresh")).toHaveAttribute("data-glyph", "+");
    expect(richBlockEl("keep")).toHaveAttribute("data-mark", "none");
  });

  it("DFV-FR-56: a selection change keeps the marking that a held edit carries", async () => {
    const { surface, editor } = await renderFinal("keep\n", "keep\n\nadded block\n", "added block");
    await act(async () => {
      caretAtEndOf(editor, "added block");
      fireEvent.keyDown(surface, { key: "Enter" });
      editor.commands.insertContent("more");
    });
    const before = runMarks();
    expect(before).toContainEqual(["more", "added"]);

    // A rebuild from the held comparison would leave "more" unmarked.
    await act(async () => {
      caretAtEndOf(editor, "keep");
      caretAtEndOf(editor, "added block");
    });
    expect(runMarks()).toEqual(before);
    expect(richBlockEl("added block")).toHaveAttribute("data-join", "true");
  });

  it("DFV-FR-56: an undo that changes how many blocks there are marks the right blocks at once", async () => {
    const { surface, editor } = await renderFinal("a\n\nb\n", "a\n\nb\n\nnew\n", "new");
    await act(async () => {
      caretAtEndOf(editor, "a");
      fireEvent.keyDown(surface, { key: "Enter" });
      editor.commands.insertContent("x");
    });
    await act(async () => {
      fireEvent.focusOut(surface);
    });
    await waitFor(() => expect(richBlockEl("x")).toHaveAttribute("data-mark", "added"));
    expect(richBlockEl("new")).toHaveAttribute("data-mark", "added");

    const live = await focusedSurface();
    await act(async () => {
      fireEvent.keyDown(live, { key: "z", metaKey: true });
    });
    expect(richBlockEl("x")).toBeUndefined();
    expect(runMarks()).toEqual([
      ["a", "none"],
      ["b", "none"],
      ["new", "added"],
    ]);
  });
});

describe("the band of a marked block (DFV-FR-BNDX)", () => {
  it("DFV-FR-BNDX: joins adjacent marked blocks and no other", async () => {
    const OLD = "keep\n";
    const NEW = "one new\n\ntwo new\n\nkeep\n\nthree new\n";
    wireBackend({
      revisions: revs(OLD, NEW),
      prefs: { diffRenderingMode: "rich", diffVisualizationMode: "final" },
    });
    renderDiff(target("notes.md"));
    await screen.findByTestId("diff-rich-final");
    await waitFor(() =>
      expect(richBlockEl("three new")).toHaveAttribute("data-mark", "added"),
    );
    expect(richBlockEl("one new")).toHaveAttribute("data-join", "true");
    // The next block is not marked, so there is no band to join.
    expect(richBlockEl("two new")).not.toHaveAttribute("data-join");
    expect(richBlockEl("keep")).not.toHaveAttribute("data-join");
    // The last block has no block after it.
    expect(richBlockEl("three new")).not.toHaveAttribute("data-join");
  });

  it("DFV-FR-BNDX: a run that ends in a list ends at its last item, with no empty paragraph after it", async () => {
    const OLD = "keep\n";
    const NEW = "keep\n\n- a\n  - nested new\n";
    wireBackend({
      revisions: revs(OLD, NEW),
      prefs: { diffRenderingMode: "rich", diffVisualizationMode: "final" },
    });
    renderDiff(target("notes.md"));
    await screen.findByTestId("diff-rich-final");
    await waitFor(() =>
      expect(document.querySelector(".diff-run li[data-mark='added']")).not.toBeNull(),
    );
    // An empty paragraph after the list would be a strip with no band.
    const doc = document.querySelector<HTMLElement>(".diff-run .ProseMirror")!;
    expect(doc.lastElementChild?.tagName).toBe("UL");
    expect(doc.querySelector("p:empty, .ProseMirror-trailingBreak")).toBeNull();
    const marked = Array.from(doc.querySelectorAll<HTMLElement>("li[data-mark='added']"));
    expect(marked.map((li) => li.textContent)).toContain("nested new");
  });
});
