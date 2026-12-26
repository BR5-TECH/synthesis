/**
 * **Ask** on a step of a diagram, in the discussion column of the document
 * (`DCR-draft-change-review.md` DCR-FR-JGBZ; `CMS-comments-storage.md`
 * CMS-FR-HCKM). Discuss without a step is in `./useHunkDiscussion.test.tsx`.
 */
import { act, renderHook } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(async (cmd: string) => {
    if (cmd === "append_log_records") return undefined;
    throw new Error(`unexpected command ${cmd}`);
  }),
}));

import { resetLogBufferForTest } from "../../logging";
import { clearAllDiscussionSessions, getDiscussionSession, setComposerAttachments } from "../../state/discussionSession";
import { resetDraftDiscussions } from "../../state/draftDiscussion";
import { proposal } from "../../test/promptProposalFixtures";
import type { Discussion } from "../../types";
import { useHunkDiscussion } from "./useHunkDiscussion";

const FILE = "docs/refunds.md";
const LINK = { input: { kind: "url", url: "https://a.example", mediaType: "text/html" }, name: "a" } as const;
const reference = (step?: { id: string; label: string }) => ({
  kind: "proposalHunk" as const,
  proposalId: "prop-1",
  hunkId: "h1",
  artifactId: FILE,
  path: FILE,
  ...(step ? { step } : {}),
});

function mount(discussions: Discussion[]) {
  const select = vi.fn();
  const { result } = renderHook(() =>
    useHunkDiscussion({
      artifactId: FILE,
      proposal: proposal({ artifactId: FILE, path: FILE }),
      discussions,
      selectDiscussion: select,
      focusComposer: vi.fn(),
      showColumn: vi.fn(),
    }),
  );
  return { result, select };
}

beforeEach(() => {
  resetLogBufferForTest();
  resetDraftDiscussions();
  clearAllDiscussionSessions();
});

describe("Ask on a step of a diagram", () => {
  it("DCR-FR-JGBZ, CMS-FR-HCKM: with no discussion of the edit, the opening comment names the step, cut to 120 characters", () => {
    const { result } = mount([]);
    act(() => result.current.askStep("h1", { id: "C", label: "x".repeat(130) }, "Refunds"));
    expect(result.current.opening?.reference).toEqual(reference({ id: "C", label: "x".repeat(120) }));
  });

  it("DCR-FR-JGBZ: with one, the step is the subject of its next message, in place of the step before it", () => {
    const existing = {
      id: "d1",
      target: { kind: "artifact", artifactId: FILE },
      fragmentTarget: null,
      comments: [{ id: "c1", author: { kind: "human", login: "me" }, body: "Why?", quotes: [], attachments: [reference()], createdAt: "" }],
      resolved: false,
      createdAt: "",
      updatedAt: "",
    } as unknown as Discussion;
    setComposerAttachments("d1", [LINK]);
    const { result, select } = mount([existing]);

    act(() => result.current.askStep("h1", { id: "B", label: "Refund" }, "Refunds"));
    act(() => result.current.askStep("h1", { id: "C", label: "Tell the shop" }, "Refunds"));

    expect(result.current.opening).toBeNull();
    expect(select).toHaveBeenLastCalledWith("d1");
    expect(getDiscussionSession("d1").attachments).toEqual([
      LINK,
      { input: reference({ id: "C", label: "Tell the shop" }), name: "Refunds: Tell the shop" },
    ]);
  });
});
