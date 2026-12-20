/**
 * DCR-FR-GJAR: the placement hook places the hunks again only when the
 * document, the hunks, or the mode change, and it renders each text of a
 * proposal once, however many hunks the proposal holds.
 */
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, renderHook, waitFor } from "@testing-library/react";
import { Editor } from "@tiptap/react";

vi.mock("./hunkMatch", async (importOriginal) => {
  const actual = await importOriginal<typeof import("./hunkMatch")>();
  return { ...actual, placeHunk: vi.fn(actual.placeHunk) };
});

import { markdownExtensions } from "../markdownFidelity";
import { placeHunk } from "./hunkMatch";
import type { EditorReview, ReviewHunk } from "./props";
import { useHunkPlacement } from "./useHunkPlacement";

const BODY = "## Purpose\n\nThe tool should talk to every mirror.\n\nIt keeps a list.";

const editors: Editor[] = [];

function editorFor(markdown: string): Editor {
  const editor = new Editor({ extensions: markdownExtensions(), content: markdown });
  editors.push(editor);
  return editor;
}

function replacement(id: string, before: string, lead: string, trail: string): ReviewHunk {
  return {
    id,
    kind: "replace",
    state: "pending",
    before,
    after: "New text.",
    lead,
    trail,
    hint: 0,
    lost: false,
    position: 1,
    total: 1,
    agent: "Agent",
    editable: true,
  };
}

function review(hunks: ReviewHunk[], onPlaced = vi.fn()): EditorReview {
  return {
    proposalId: "p1",
    hunks,
    focused: null,
    busy: false,
    onFocus: vi.fn(),
    onReveal: vi.fn(),
    onAccept: vi.fn(),
    onReject: vi.fn(),
    onDiscuss: vi.fn(),
    onEdit: vi.fn(),
    onPlaced,
  };
}

function parseSpy(editor: Editor) {
  const storage = editor.storage as unknown as {
    markdown: { parser: { parse: (s: string) => string } };
  };
  return vi.spyOn(storage.markdown.parser, "parse");
}

const PROSE = replacement("prose", "The tool should talk to every mirror.", "## Purpose\n\n", "\n\nIt keeps");

afterEach(() => {
  cleanup();
  while (editors.length > 0) editors.pop()?.destroy();
  vi.mocked(placeHunk).mockClear();
  vi.restoreAllMocks();
});

describe("placing again only on a change (DCR-FR-GJAR)", () => {
  it("DCR-FR-GJAR: a new review object that holds the same hunks places nothing", async () => {
    const editor = editorFor(BODY);
    const hunks = [PROSE];
    const onPlaced = vi.fn();
    const { rerender, result } = renderHook(
      ({ r }) => useHunkPlacement(editor, r, 0, "wysiwyg"),
      { initialProps: { r: review(hunks, onPlaced) } },
    );
    await waitFor(() => expect(result.current.placedHunks).toHaveLength(1));
    const placements = vi.mocked(placeHunk).mock.calls.length;
    expect(placements).toBeGreaterThan(0);
    // The owner renders again and builds a new review around the same hunks.
    rerender({ r: { ...review(hunks, onPlaced), busy: true } });
    rerender({ r: { ...review(hunks, onPlaced), focused: "prose" } });
    expect(vi.mocked(placeHunk).mock.calls.length).toBe(placements);
    expect(result.current.placedHunks).toHaveLength(1);
  });

  it("DCR-FR-GJAR: new hunks and a new document each place again", async () => {
    const editor = editorFor(BODY);
    const { rerender, result } = renderHook(
      ({ hunks, version }) => useHunkPlacement(editor, review(hunks), version, "wysiwyg"),
      { initialProps: { hunks: [PROSE], version: 0 } },
    );
    await waitFor(() => expect(result.current.placedHunks).toHaveLength(1));
    const first = vi.mocked(placeHunk).mock.calls.length;
    const hunks = [PROSE];
    rerender({ hunks, version: 0 });
    const second = vi.mocked(placeHunk).mock.calls.length;
    expect(second).toBeGreaterThan(first);
    // The same hunks over a new document place again.
    rerender({ hunks, version: 1 });
    expect(vi.mocked(placeHunk).mock.calls.length).toBeGreaterThan(second);
    // A decision: the hunk is now accepted, so it is no longer drawn.
    rerender({ hunks: [{ ...PROSE, state: "accepted" }], version: 1 });
    await waitFor(() => expect(result.current.placedHunks).toHaveLength(0));
  });
});

describe("rendering each text of a proposal once (DCR-FR-GJAR)", () => {
  it("DCR-FR-GJAR: a proposal with more texts than any fixed cache renders none of them again", async () => {
    const editor = editorFor(BODY);
    const spy = parseSpy(editor);
    // 120 hunks with three texts each: 360 texts in all.
    const hunks = Array.from({ length: 120 }, (_, i) =>
      replacement(`h${i}`, `Sentence number ${i} of the list.`, `Lead ${i} text.`, `Trail ${i} text.`),
    );
    const { rerender } = renderHook(
      ({ version }) => useHunkPlacement(editor, review(hunks), version, "wysiwyg"),
      { initialProps: { version: 0 } },
    );
    await waitFor(() => expect(spy.mock.calls.length).toBeGreaterThanOrEqual(360));
    const parses = spy.mock.calls.length;
    const placements = vi.mocked(placeHunk).mock.calls.length;
    rerender({ version: 1 });
    rerender({ version: 2 });
    // Each new document placed every hunk again, and rendered no text again.
    expect(vi.mocked(placeHunk).mock.calls.length).toBe(placements + 2 * hunks.length);
    expect(spy.mock.calls.length).toBe(parses);
  });

  it("DCR-FR-GJAR: the texts of a hunk that is no longer placed are not kept", async () => {
    const editor = editorFor(BODY);
    const spy = parseSpy(editor);
    const { rerender, result } = renderHook(
      ({ hunks }) => useHunkPlacement(editor, review(hunks), 0, "wysiwyg"),
      { initialProps: { hunks: [PROSE] } },
    );
    await waitFor(() => expect(result.current.placedHunks).toHaveLength(1));
    rerender({ hunks: [{ ...PROSE, state: "accepted" }] });
    await waitFor(() => expect(result.current.placedHunks).toHaveLength(0));
    const parses = spy.mock.calls.length;
    // The hunk comes back undecided, so its texts are rendered again.
    rerender({ hunks: [PROSE] });
    await waitFor(() => expect(result.current.placedHunks).toHaveLength(1));
    expect(spy.mock.calls.length).toBeGreaterThan(parses);
  });
});
