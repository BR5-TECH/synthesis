/**
 * The discussions control and the floating discussion panel when the read of
 * the item's discussions failed (`ACT-action-control.md` ACT-FR-KWTE,
 * ACT-FR-20).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string) =>
    cmd === "append_log_records"
      ? Promise.resolve()
      : Promise.reject(new Error(`unexpected command ${cmd}`)),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async () => () => {},
}));

import { ActionControl } from "./ActionControl";
import type { UseDiscussionsResult } from "../hooks/useDiscussions";
import { resetLogBufferForTest } from "../logging";
import { resetDiscussionFocus } from "../state/discussionFocus";
import { DISCUSSIONS_LOAD_FAILED } from "./loadFailureText";

function discussions(over: Partial<UseDiscussionsResult> = {}): UseDiscussionsResult {
  return {
    target: { kind: "artifact", artifactId: "review.flow" },
    discussions: [],
    agents: [],
    pendingTurns: [],
    turnFailures: {},
    failedTurns: {},
    imageNotices: {},
    retryingTurnIds: new Set(),
    retryTurn: async () => {},
    cancelTurn: async () => {},
    identity: null,
    identityError: null,
    retryIdentity: async () => {},
    unresolved: 0,
    loadFailed: false,
    retryLoad: () => {},
    errors: {},
    open: async () => {
      throw new Error("not used");
    },
    reply: async () => {},
    setResolved: async () => {},
    ...over,
  };
}

beforeEach(() => {
  resetLogBufferForTest();
  resetDiscussionFocus();
});
afterEach(() => {
  cleanup();
  resetLogBufferForTest();
});

describe("a failed read of the discussions (ACT-FR-KWTE)", () => {
  it("ACT-FR-KWTE, ACT-FR-20: the discussions control renders with no count", () => {
    // A count that the hook still holds does not show while the read failed.
    render(<ActionControl discussions={discussions({ loadFailed: true, unresolved: 2 })} itemNoun="flow" />);
    const control = screen.getByRole("button", { name: "Show discussion" });
    expect(control.textContent?.trim()).toBe("");
    expect(control).not.toHaveTextContent("2");
  });

  it("ACT-FR-KWTE: the panel shows the line and Retry in place of the discussions", async () => {
    const retryLoad = vi.fn();
    render(
      <ActionControl discussions={discussions({ loadFailed: true, retryLoad })} itemNoun="flow" />,
    );
    await userEvent.click(screen.getByRole("button", { name: "Show discussion" }));

    const panel = screen.getByRole("dialog", { name: "Discussion" });
    const line = within(panel).getByTestId("action-control-discussions-failed");
    expect(line).toHaveTextContent(DISCUSSIONS_LOAD_FAILED);
    // The line stands alone: no discussion, no resolved disclosure beside it.
    const body = panel.querySelector(".action-control__panel-body")!;
    expect(Array.from(body.children)).toEqual([line]);
    expect(within(panel).queryByRole("button", { name: /resolved/ })).not.toBeInTheDocument();
    await userEvent.click(within(line).getByRole("button", { name: "Retry" }));
    expect(retryLoad).toHaveBeenCalledTimes(1);
  });

  it("ACT-FR-KWTE: a Retry whose answer holds no discussion closes the panel and gives the focus back", async () => {
    const view = render(<ActionControl discussions={discussions({ loadFailed: true })} itemNoun="flow" />);
    await userEvent.click(screen.getByRole("button", { name: "Show discussion" }));
    const line = screen.getByTestId("action-control-discussions-failed");
    within(line).getByRole("button", { name: "Retry" }).focus();

    // The read answers with no discussion.
    view.rerender(<ActionControl discussions={discussions({ loadFailed: false })} itemNoun="flow" />);

    expect(screen.queryByRole("dialog", { name: "Discussion" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Show discussion/ })).not.toBeInTheDocument();
    expect(document.activeElement).not.toBe(document.body);
    expect(document.activeElement?.className).toContain("draft-actions__toggle");
  });

  it("ACT-FR-KWTE: a Retry whose answer holds a discussion keeps the panel open", async () => {
    const view = render(<ActionControl discussions={discussions({ loadFailed: true })} itemNoun="flow" />);
    await userEvent.click(screen.getByRole("button", { name: "Show discussion" }));

    const thread = {
      id: "d1",
      target: { kind: "artifact", artifactId: "review.flow" },
      resolved: false,
      comments: [],
    } as unknown as UseDiscussionsResult["discussions"][number]["thread"];
    view.rerender(
      <ActionControl
        discussions={discussions({ discussions: [{ thread, anchor: null }], unresolved: 1 })}
        itemNoun="flow"
      />,
    );

    expect(screen.getByRole("dialog", { name: "Discussion" })).toBeInTheDocument();
    expect(screen.queryByTestId("action-control-discussions-failed")).not.toBeInTheDocument();
  });

  it("ACT-FR-20: with no failure and no discussion, no discussions control renders", () => {
    render(<ActionControl discussions={discussions()} itemNoun="flow" />);
    expect(screen.queryByRole("button", { name: /Show discussion/ })).not.toBeInTheDocument();
  });
});
