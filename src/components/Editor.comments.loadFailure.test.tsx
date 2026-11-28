/**
 * A failed read of the fragment discussions of the artifact that the editor
 * shows (`CMT-comments.md` CMT-FR-ZZSU): the discussion column says that the
 * comments could not be loaded, with Retry, and the text shows no fragment
 * highlight. A Retry that answers renders the highlight and the card.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";

import { Editor } from "./Editor";
import { EditSessionStore } from "../state/editSessions";
import { resetLogBufferForTest } from "../logging";
import { BODY, makeThread, openColumn, wireBackend } from "../test/editorCommentsFixtures";
import type { Backend } from "../test/editorCommentsFixtures";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
}));

/** While true, every `list_discussions` for the artifact rejects. */
let failing: boolean;

beforeEach(() => {
  resetLogBufferForTest();
  failing = true;
  invokeMock.mockReset();
  Element.prototype.scrollIntoView = vi.fn();
});
afterEach(() => {
  cleanup();
  resetLogBufferForTest();
});

async function mount() {
  const backend: Backend = {
    load: { body: BODY, checksum: "ck1" },
    threads: [makeThread()],
    calls: [],
  };
  wireBackend(invokeMock, backend);
  const answer = invokeMock.getMockImplementation()!;
  invokeMock.mockImplementation((cmd: string, args: unknown) => {
    if (cmd === "append_log_records") return Promise.resolve();
    const target = (args as { target?: { kind?: string } } | undefined)?.target?.kind;
    if (cmd === "list_discussions" && target === "artifact" && failing) {
      return Promise.reject(new Error("io error: disk"));
    }
    return answer(cmd, args);
  });
  render(<Editor artifactId="a.md" artifactName="a.md" artifactType="skill" sessions={new EditSessionStore()} />);
  await screen.findByLabelText("artifact body");
}

const marks = () => Array.from(document.querySelectorAll<HTMLElement>("[data-comment-thread]"));
const commentsLine = () =>
  screen.queryAllByRole("alert").find((el) => el.textContent?.includes("Comments could not be loaded.")) ?? null;

describe("the editor's discussion column when the comments cannot be read (CMT-FR-ZZSU)", () => {
  it("CMT-FR-ZZSU: the column says the comments could not be loaded, with Retry, and the text shows no fragment highlight", async () => {
    await mount();
    const column = await openColumn();

    await waitFor(() => expect(commentsLine()).not.toBeNull());
    expect(column).toContainElement(commentsLine());
    expect(within(commentsLine()!).getByRole("button", { name: "Retry" })).toBeInTheDocument();
    expect(marks()).toHaveLength(0);
    expect(screen.queryByTestId("comment-thread-t1")).not.toBeInTheDocument();
  });

  it("CMT-FR-ZZSU: a Retry that answers renders the fragment highlight and its card", async () => {
    await mount();
    await openColumn();
    await waitFor(() => expect(commentsLine()).not.toBeNull());

    failing = false;
    fireEvent.click(within(commentsLine()!).getByRole("button", { name: "Retry" }));

    await waitFor(() => expect(marks()).toHaveLength(1));
    expect(marks()[0]).toHaveAttribute("data-comment-thread", "t1");
    expect(await screen.findByTestId("comment-thread-t1")).toBeInTheDocument();
    expect(commentsLine()).toBeNull();
  });
});
