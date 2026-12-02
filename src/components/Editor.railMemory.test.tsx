/**
 * The Editor tab's column shows the discussion the author left it on after a
 * tab switch (`../../specifications/ui/DDS-draft-discussion.md` DDS-FR-WTNQ).
 * A tab switch unmounts the Editor, so the test unmounts it and renders it
 * again over the same backend.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { Editor } from "./Editor";
import { EditSessionStore } from "../state/editSessions";
import { resetDiscussionColumns } from "../state/discussionColumn";
import { resetLogBufferForTest } from "../logging";
import { BODY, makeThread, wireBackend } from "../test/editorCommentsFixtures";
import type { Backend } from "../test/editorCommentsFixtures";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
}));

beforeEach(() => {
  resetLogBufferForTest();
  resetDiscussionColumns();
  invokeMock.mockReset();
  Element.prototype.scrollIntoView = vi.fn();
});

afterEach(cleanup);

const whole = (id: string) =>
  makeThread({ id, target: { kind: "artifact", artifactId: "a.md" }, fragmentTarget: null });

function mount(sessions: EditSessionStore) {
  return render(
    <Editor artifactId="a.md" artifactName="a.md" artifactType="skill" sessions={sessions} />,
  );
}

const column = () => screen.getByTestId("editor-discussion-column");

describe("the Editor tab keeps its discussion (DDS-FR-WTNQ)", () => {
  it("DDS-FR-WTNQ, CVP-FR-47: the discussion the author chose shows again after a tab switch", async () => {
    const backend: Backend = {
      load: { body: BODY, checksum: "ck1" },
      threads: [whole("w1"), whole("w2")],
      calls: [],
    };
    wireBackend(invokeMock, backend);
    const sessions = new EditSessionStore();
    const view = mount(sessions);
    await screen.findByLabelText("artifact body");
    await waitFor(() => expect(within(column()).getAllByRole("tab")).toHaveLength(2));
    const shownId = () =>
      column().querySelector("[data-testid^='comment-thread-']")?.getAttribute("data-testid");
    await waitFor(() => expect(shownId()).toBeTruthy());
    const first = shownId();
    const second = within(column())
      .getAllByRole("tab")
      .find((t) => t.getAttribute("aria-selected") !== "true")!;
    await userEvent.click(second);
    const chosen = await waitFor(() => {
      const shown = shownId();
      expect(shown).toBeTruthy();
      expect(shown).not.toBe(first);
      return shown;
    });
    expect(second).toHaveAttribute("aria-selected", "true");
    view.unmount();

    mount(sessions);
    await screen.findByLabelText("artifact body");
    expect(await within(column()).findByTestId(chosen!)).toBeInTheDocument();
    const selected = within(column())
      .getAllByRole("tab")
      .filter((t) => t.getAttribute("aria-selected") === "true");
    expect(selected).toHaveLength(1);
  });
});
