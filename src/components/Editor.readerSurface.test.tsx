/**
 * Two parts of the Editor that the Document tab reader leans on
 * (`../../specifications/ui/DTV-document-text-viewer.md` DTV-FR-HCHX,
 * DTV-FR-SPUB; `EDT-editor.md` EDT-FR-IGZL, EDT-FR-85):
 *
 * - on a surface that takes no input, each HTML comment chip is a tab stop of
 *   its own, and only there;
 * - an image whose answer arrives after the surface changed is still drawn.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import type { Editor as TiptapEditor } from "@tiptap/react";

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
import type { EditorImageHost } from "./hostImages";

let body = "";

beforeEach(() => {
  resetLogBufferForTest();
  invokeMock.mockReset();
  invokeMock.mockImplementation(async (cmd: string) => {
    if (cmd === "load_artifact_contents_by_id") return { body, checksum: "ck1" };
    if (cmd === "append_log_records") return undefined;
    return Promise.reject(new Error(`unexpected invoke ${cmd}`));
  });
});
afterEach(() => {
  cleanup();
  resetLogBufferForTest();
});

const pmEl = () => document.querySelector(".ProseMirror") as HTMLElement;
const tiptap = () => (pmEl() as unknown as { editor: TiptapEditor }).editor;

function editor(sessions: EditSessionStore, readOnly: boolean, imageHost?: EditorImageHost) {
  return (
    <Editor
      artifactId="a.md"
      artifactName="a.md"
      sessions={sessions}
      readOnly={readOnly}
      showComments={false}
      showActions={false}
      imageHost={imageHost}
    />
  );
}

describe("DTV-FR-HCHX: a chip is a tab stop on a surface that takes no input", () => {
  it("DTV-FR-HCHX, EDT-FR-IGZL: read-only, a chip takes focus and shows its tooltip; editable, it is no tab stop", async () => {
    body = "Body <!-- a note --> text.\n";
    const sessions = new EditSessionStore();
    const view = render(editor(sessions, true));
    const chip = await screen.findByRole("img", { name: "HTML comment" });
    await waitFor(() => expect(chip).toHaveAttribute("tabindex", "0"));

    act(() => chip.focus());
    expect(await screen.findByRole("tooltip")).toHaveTextContent("a note");
    act(() => chip.blur());
    await waitFor(() => expect(screen.queryByRole("tooltip")).toBeNull());

    view.rerender(editor(sessions, false));
    await waitFor(() =>
      expect(screen.getByRole("img", { name: "HTML comment" })).not.toHaveAttribute("tabindex"),
    );
  });
});

describe("EDT-FR-85: an answer that arrives after the surface changed", () => {
  it("EDT-FR-85, DTV-FR-SPUB: is still drawn, and the destination is asked about one time", async () => {
    body = "Text ![pic](data:image/png;base64,AAAA) here.\n";
    let answer: (src: string | null) => void = () => {};
    const resolve = vi.fn(
      () =>
        new Promise<string | null>((r) => {
          answer = r;
        }),
    );
    render(editor(new EditSessionStore(), false, { resolve }));
    await waitFor(() => expect(resolve).toHaveBeenCalledTimes(1));

    // The document changes while the answer is in flight, so the resolution
    // runs again before the answer comes.
    act(() => {
      tiptap().chain().insertContentAt(1, "More ").run();
    });
    await act(async () => answer("data:image/png;base64,AAAA"));

    await waitFor(() => {
      const img = pmEl().querySelector<HTMLImageElement>("img[data-destination]");
      expect(img?.getAttribute("src")).toBe("data:image/png;base64,AAAA");
      expect(img).not.toHaveAttribute("aria-busy", "true");
    });
    expect(resolve).toHaveBeenCalledTimes(1);
  });
});
