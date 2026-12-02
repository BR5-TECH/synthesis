/**
 * EFR-FR-VSHV: a read-only Editor — the prompt of a draft its graduation holds
 * (NAW-FR-44) — finds and does not replace
 * (`../../specifications/ui/EFR-editor-find-replace.md`).
 *
 * The shell's routing is covered in `saveActions.find.test.ts` and
 * `App.menu.find.test.tsx`; here the store mutation the shell performs drives
 * the Editor directly, as in `Editor.find.test.tsx`.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";

import { Editor } from "./Editor";
import { EditSessionStore } from "../state/editSessions";
import { CURRENT_MATCH_CLASS, MATCH_CLASS } from "./findHighlight";
import { resetLogBufferForTest } from "../logging";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
}));

const BODY = "# Title\n\nsession one, session two";

beforeEach(() => {
  resetLogBufferForTest();
  invokeMock.mockReset();
  invokeMock.mockImplementation(async (cmd: string) => {
    if (cmd === "load_artifact_contents_by_id") return { body: BODY, checksum: "ck1" };
    if (cmd === "append_log_records") return undefined;
    return Promise.reject(new Error(`unexpected invoke ${cmd}`));
  });
});

afterEach(() => {
  cleanup();
});

function editor(sessions: EditSessionStore, readOnly: boolean) {
  return (
    <Editor
      artifactId="a.md"
      artifactName="a.md"
      artifactType="skill"
      sessions={sessions}
      readOnly={readOnly}
    />
  );
}

async function renderReadOnly() {
  const sessions = new EditSessionStore();
  const result = render(editor(sessions, true));
  await screen.findByRole("heading", { name: "Title" });
  return Object.assign(sessions, { rerenderAs: (ro: boolean) => result.rerender(editor(sessions, ro)) });
}

describe("a read-only Editor (EFR-FR-VSHV)", () => {
  it("EFR-FR-VSHV, EFR-FR-DOQR: opens the Find panel and highlights its matches", async () => {
    const sessions = await renderReadOnly();
    act(() => sessions.setFind("a.md", { form: "find", query: "session" }));

    expect(await screen.findByTestId("find-panel")).toHaveAttribute("data-form", "find");
    expect(screen.getByTestId("find-count")).toHaveTextContent("1/2");
    expect(document.querySelectorAll(`.${MATCH_CLASS}`)).toHaveLength(2);
    expect(document.querySelector(`.${CURRENT_MATCH_CLASS}`)).toHaveTextContent("session");
  });

  it("EFR-FR-VSHV: a held Find & Replace form shows as Find, with no replacement row", async () => {
    const sessions = await renderReadOnly();
    act(() =>
      sessions.setFind("a.md", { form: "replace", query: "session", replacement: "turn" }),
    );

    expect(await screen.findByTestId("find-panel")).toHaveAttribute("data-form", "find");
    expect(screen.queryByLabelText("Replace with")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Replace All" })).not.toBeInTheDocument();
    // The held form is kept for when the Editor takes edits again.
    expect(sessions.get("a.md")?.find.form).toBe("replace");
    // Enter walks the matches and rewrites nothing.
    fireEvent.keyDown(screen.getByLabelText("Find"), { key: "Enter" });
    expect(screen.getByTestId("find-count")).toHaveTextContent("2/2");
    expect(sessions.get("a.md")?.buffer).toBe(BODY);
    expect(sessions.get("a.md")?.dirty).toBe(false);
  });

  it("EFR-FR-VSHV: the held Find & Replace form comes back when the Editor takes edits again", async () => {
    const sessions = await renderReadOnly();
    act(() =>
      sessions.setFind("a.md", { form: "replace", query: "session", replacement: "turn" }),
    );
    expect(await screen.findByTestId("find-panel")).toHaveAttribute("data-form", "find");

    sessions.rerenderAs(false);
    expect(await screen.findByLabelText("Replace with")).toHaveValue("turn");
    expect(screen.getByTestId("find-panel")).toHaveAttribute("data-form", "replace");
  });
});
