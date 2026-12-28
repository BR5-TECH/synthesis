/**
 * The count of the author's asks to see a change in the document
 * (`../../specifications/ui/DDS-task-discussion.md` DDS-FR-PBXN;
 * `CMT-comments.md` CMT-FR-48).
 */
import { beforeEach, describe, expect, it } from "vitest";

import {
  taskDiscussionState,
  resetTaskDiscussions,
  revealHunk,
  setFocusedHunk,
} from "./taskDiscussion";

beforeEach(() => {
  resetTaskDiscussions();
});

describe("DDS-FR-PBXN, CMT-FR-48: revealing a change", () => {
  it("DDS-FR-PBXN: puts the review on the change and counts the ask, also for the change it is on", () => {
    expect(taskDiscussionState("d1").hunkReveal).toBe(0);
    revealHunk("d1", "h2");
    expect(taskDiscussionState("d1")).toMatchObject({ focusedHunkId: "h2", hunkReveal: 1 });
    revealHunk("d1", "h2");
    expect(taskDiscussionState("d1")).toMatchObject({ focusedHunkId: "h2", hunkReveal: 2 });
  });

  it("DDS-FR-PBXN: a move of the review is not an ask to see the change", () => {
    revealHunk("d1", "h1");
    setFocusedHunk("d1", "h3");
    expect(taskDiscussionState("d1")).toMatchObject({ focusedHunkId: "h3", hunkReveal: 1 });
  });

  it("DDS-FR-PBXN: each task counts its own asks, and a reset clears them", () => {
    revealHunk("d1", "h1");
    expect(taskDiscussionState("d2").hunkReveal).toBe(0);
    resetTaskDiscussions();
    expect(taskDiscussionState("d1").hunkReveal).toBe(0);
  });
});
