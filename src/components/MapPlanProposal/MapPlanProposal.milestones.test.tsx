/**
 * The milestone rows of a plan proposal (`MPV-map-proposal-review.md`
 * MPV-FR-MSKC .. MPV-FR-MSOK): their fields, their counts, the issue rows that
 * wait for them, and their outcome. The backend is mocked at `invoke`.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
const listeners = new Map<string, Set<(e: { payload: unknown }) => void>>();
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (event: string, cb: (e: { payload: unknown }) => void) => {
    const set = listeners.get(event) ?? new Set();
    set.add(cb);
    listeners.set(event, set);
    return () => set.delete(cb);
  }),
}));
vi.mock("../../logging", () => ({
  logDebug: vi.fn(),
  logInfo: vi.fn(),
  logWarn: vi.fn(),
  logError: vi.fn(),
  flushLogs: vi.fn(),
}));

import { resetToasts } from "../../state/toasts";
import { opCounts, rowOp, rowRef, summaryOf } from "../../state/mapPlan/derive";
import {
  createMilestoneRow,
  createRow,
  modifyMilestoneRow,
  modifyRow,
  proposal,
} from "../../test/mapPlanFixtures";
import { backend, callsOf, renderReview } from "../../test/mapPlanReviewHarness";
import type { RowChange } from "../../types";
import { blockWord, issueCount } from "./words";

const close: RowChange = { field: "state", before: "open", after: "closed" };

async function openSheet() {
  const user = userEvent.setup();
  await user.click(screen.getByTestId("map-plan-entry-toggle"));
  const sheet = await screen.findByTestId("pp-sheet");
  return { user, sheet };
}

const detail = () => screen.getByTestId("pp-detail");

beforeEach(() => {
  invokeMock.mockReset();
  listeners.clear();
  resetToasts();
});

afterEach(cleanup);

describe("derived words of a milestone row", () => {
  it("MPV-FR-UXHR, MPV-FR-ENVX, MPV-FR-WKNB, MPV-FR-PBAD: the operation, the reference, the summary, and the count", () => {
    const rows = [
      createMilestoneRow("m", "Beta"),
      modifyMilestoneRow("c", 3, "Gamma", [close]),
      createRow("i", "Build", {}, { milestoneRow: "m" }),
      modifyRow("x", 7, "Seven", [{ field: "close", before: "open", after: "closed", reason: "not_planned" }]),
    ];
    expect(rows.map(rowOp)).toEqual(["added", "changed", "added", "withdrawn"]);
    expect(rows.map(rowRef)).toEqual(["new", "milestone 3", "new", "#7"]);
    const p = proposal(rows);
    expect(opCounts(p)).toBe("1 changed, 2 added, 1 withdrawn");
    expect(summaryOf(proposal([modifyMilestoneRow("c", 3, "Gamma", [close])]))).toBe("1 changed");
    expect(issueCount(p)).toBe("2 issues, 2 milestones");
    expect(issueCount(proposal([createMilestoneRow("m", "Beta")]))).toBe("1 milestone");
    expect(issueCount(proposal([createRow("a", "A")]))).toBe("1 issue");
  });

  it("MPV-FR-MSWT: the block of a row names its parent or its milestone", () => {
    const blocked = (on: "parent" | "milestone" | undefined, reason: "waiting" | "rejected" | "failed") =>
      blockWord(createRow("i", "I", { blockedBy: { rowKey: "m", reason, on } }));
    expect(blocked("milestone", "waiting")).toBe("Waiting for its milestone");
    expect(blocked("milestone", "rejected")).toBe("Its milestone was rejected");
    expect(blocked("milestone", "failed")).toBe("Its milestone failed");
    expect(blocked("parent", "waiting")).toBe("Waiting for its parent");
    expect(blocked(undefined, "rejected")).toBe("Its parent was rejected");
  });
});

describe("milestone rows in the sheet", () => {
  it("MPV-FR-MSKC, MPV-FR-OCYF: a new milestone shows the chip of a milestone and its description and due date", async () => {
    const p = proposal([createMilestoneRow("m", "Beta release", { description: "Ship the beta", due: "2027-02-03" })]);
    await renderReview(backend(invokeMock, p));
    await screen.findByText("1 added");
    await openSheet();
    expect(within(detail()).getByTestId("flow-kind-chip")).toHaveAttribute("data-kind", "milestone");
    expect(within(detail()).getByRole("heading", { name: "Beta release" })).toBeInTheDocument();
    const fields = within(detail()).getByTestId("pp-fields");
    expect(within(fields).getByText("Description")).toBeInTheDocument();
    expect(within(fields).getByText("Ship the beta")).toHaveClass("pp-v--new");
    expect(within(fields).getByText("2027-02-03")).toHaveClass("pp-v--mono");
    expect(within(detail()).queryByTestId("pp-body-diff")).toBeNull();
  });

  it("MPV-FR-MSKC: a milestone change shows each field before and after, in order, and none for a removed due date", async () => {
    const p = proposal([
      modifyMilestoneRow("c", 4, "Old name", [
        { field: "due", before: "2026-12-01", after: null },
        { field: "title", before: "Old name", after: "New name" },
        { field: "description", before: "", after: "Fresh words" },
      ]),
    ]);
    await renderReview(backend(invokeMock, p));
    await screen.findByText("1 changed");
    await openSheet();
    expect(within(detail()).getByText("milestone 4")).toBeInTheDocument();
    const fields = within(detail()).getByTestId("pp-fields");
    const labels = Array.from(fields.querySelectorAll(".pp-fields__k")).map((e) => e.textContent);
    expect(labels).toEqual(["Title", "Description", "Due"]);
    expect(within(fields).getByText("Old name", { selector: ".pp-text-old" })).toBeInTheDocument();
    expect(within(fields).getByText("New name")).toHaveClass("pp-text-new");
    expect(within(fields).getByText("2026-12-01")).toHaveClass("pp-v--old");
    const none = within(fields).getAllByText("none");
    expect(none.some((e) => e.classList.contains("pp-v--new"))).toBe(true);
  });

  it("MPV-FR-MSCL: a close shows the state change, the counts of the plan issues, and a named Accept", async () => {
    const p = proposal([modifyMilestoneRow("c", 4, "Beta", [close], { openIssues: 0, closedIssues: 6 })]);
    await renderReview(backend(invokeMock, p));
    await screen.findByText("1 changed");
    await openSheet();
    const fields = within(detail()).getByTestId("pp-fields");
    expect(within(fields).getByText("open")).toHaveClass("pp-v--old");
    expect(within(fields).getByText("closed")).toHaveClass("pp-v--new");
    expect(within(fields).getByTestId("pp-milestone-counts")).toHaveTextContent("6 closed and 0 open plan issues");
    expect(within(detail()).getByRole("button", { name: "Accept: milestone closed" })).toBeEnabled();
  });

  it("MPV-FR-MSCL: a reopen is named on Accept, and a change with no state change shows no counts", async () => {
    const reopen: RowChange = { field: "state", before: "closed", after: "open" };
    const p = proposal([
      modifyMilestoneRow("r", 2, "Old", [reopen], { openIssues: 1 }),
      modifyMilestoneRow("n", 3, "Other", [{ field: "title", before: "Other", after: "Renamed" }]),
    ]);
    await renderReview(backend(invokeMock, p));
    await screen.findByText("2 changed");
    const { user, sheet } = await openSheet();
    expect(within(detail()).getByRole("button", { name: "Accept: milestone open" })).toBeEnabled();
    await user.click(within(sheet).getAllByTestId("pp-nav")[1]);
    expect(within(detail()).queryByTestId("pp-milestone-counts")).toBeNull();
    expect(within(detail()).getByRole("button", { name: "Accept" })).toBeEnabled();
  });

  it("MPV-FR-MSWT: an issue row waits for its milestone row, names it, and cannot be accepted", async () => {
    const p = proposal([
      createMilestoneRow("m", "Beta release"),
      createRow(
        "i",
        "Build the thing",
        { blockedBy: { rowKey: "m", reason: "waiting", on: "milestone" } },
        { milestoneRow: "m" },
      ),
      modifyRow(
        "c",
        9,
        "Nine",
        [{ field: "milestone", before: null, after: { row: "m" } }],
        { blockedBy: { rowKey: "m", reason: "waiting", on: "milestone" } },
      ),
    ]);
    await renderReview(backend(invokeMock, p));
    await screen.findByText("1 changed, 2 added");
    const { user, sheet } = await openSheet();
    const nav = within(sheet).getAllByTestId("pp-nav");
    for (const at of [1, 2]) {
      await user.click(nav[at]);
      const fields = within(detail()).getByTestId("pp-fields");
      expect(within(fields).getByText("Milestone")).toBeInTheDocument();
      expect(within(fields).getByText("Beta release")).toHaveClass("pp-v--new");
      expect(within(detail()).getByText("Waiting for its milestone: Beta release")).toBeInTheDocument();
      const accept = within(detail()).getByRole("button", { name: "Accept" });
      expect(accept).toBeDisabled();
      expect(accept).toHaveAccessibleDescription("Waiting for its milestone: Beta release");
      expect(within(detail()).getByRole("button", { name: "Reject" })).toBeEnabled();
    }
  });

  it("MPV-FR-MSWT: a rejected or failed milestone row leaves the issue row with its reason, and Reject stays", async () => {
    const p = proposal([
      createMilestoneRow("m", "Beta", {}, { state: "rejected" }),
      createRow("i", "Build", { blockedBy: { rowKey: "m", reason: "rejected", on: "milestone" } }, { milestoneRow: "m" }),
      createMilestoneRow("f", "Gamma", {}, { state: "failed", error: { code: "milestone_title_taken", message: "x" } }),
      createRow("j", "Test", { blockedBy: { rowKey: "f", reason: "failed", on: "milestone" } }, { milestoneRow: "f" }),
    ]);
    await renderReview(backend(invokeMock, p));
    await screen.findByText("2 of 4");
    const { user, sheet } = await openSheet();
    const nav = within(sheet).getAllByTestId("pp-nav");
    await user.click(nav[1]);
    expect(within(detail()).getByText("Its milestone was rejected: Beta")).toBeInTheDocument();
    expect(within(detail()).getByRole("button", { name: "Accept" })).toBeDisabled();
    await user.click(nav[3]);
    expect(within(detail()).getByText("Its milestone failed: Gamma")).toBeInTheDocument();
    expect(within(detail()).getByRole("button", { name: "Reject" })).toBeEnabled();
  });

  it("MPV-FR-MSOK, MPV-FR-XYDR: an applied milestone row links to its milestone, and Accept sends the decision of that row alone", async () => {
    const accepted = createMilestoneRow("m", "Beta", {}, {
      state: "accepted",
      result: { milestoneNumber: 5, milestoneUrl: "https://github.com/acme/widgets/milestone/5" },
    });
    const b = backend(invokeMock, proposal([createMilestoneRow("m", "Beta"), createMilestoneRow("n", "Other")]));
    b.accept = async () => (b.proposal = proposal([accepted, createMilestoneRow("n", "Other")]));
    await renderReview(b);
    await screen.findByText("2 added");
    const { user } = await openSheet();
    await user.click(within(detail()).getByRole("button", { name: "Accept" }));
    expect(callsOf(b, "accept_map_plan_row")).toEqual([{ discussionId: "t1", proposalId: "p1", rowKey: "m" }]);
    await user.click(within(screen.getByTestId("pp-sheet")).getAllByTestId("pp-nav")[0]);
    const link = await screen.findByRole("link", { name: /milestone 5/ });
    expect(link).toHaveAttribute("href", "https://github.com/acme/widgets/milestone/5");
    await user.click(link);
    expect(callsOf(b, "open_tracker_link")).toEqual([{ url: "https://github.com/acme/widgets/milestone/5" }]);
  });

  it("MPV-FR-MSOK, MPV-FR-WQKV: a failed close names the open issues, and a stale milestone says it changed", async () => {
    const message = "The milestone has open plan issues: #3, #8. Close them first. Nothing was sent.";
    const p = proposal([
      modifyMilestoneRow("c", 1, "Beta", [close], {}, { state: "failed", error: { code: "milestone_has_open_issues", message } }),
      modifyMilestoneRow("s", 2, "Gamma", [close], {}, { state: "failed", error: { code: "changed_on_tracker", message: "x" } }),
      createMilestoneRow("d", "Beta", {}, { state: "failed", error: { code: "milestone_title_taken", message: "x" } }),
    ]);
    await renderReview(backend(invokeMock, p));
    await screen.findByText("2 changed, 1 added");
    const { user, sheet } = await openSheet();
    const nav = within(sheet).getAllByTestId("pp-nav");
    await user.click(nav[0]);
    expect(within(detail()).getByTestId("pp-failure")).toHaveTextContent(message);
    expect(within(detail()).queryByRole("button", { name: "Accept" })).toBeNull();
    await user.click(nav[1]);
    expect(within(detail()).getByTestId("pp-failure")).toHaveTextContent(
      "GitHub refused the edit: the milestone changed after it was read. Nothing was sent.",
    );
    await user.click(nav[2]);
    expect(within(detail()).getByTestId("pp-failure")).toHaveTextContent("Another milestone has this title. Nothing was sent.");
  });

  it("MPV-FR-PBAD: the header counts issues and milestones apart", async () => {
    const p = proposal([createRow("i", "Issue"), createMilestoneRow("m", "Beta"), createMilestoneRow("n", "Gamma")]);
    await renderReview(backend(invokeMock, p));
    await screen.findByText("3 added");
    await openSheet();
    expect(screen.getByTestId("pp-sheet")).toHaveTextContent("1 issue, 2 milestones");
  });
  it("MPV-FR-NOZO, MPR-FR-OMDY: a milestone create that failed for a temporary cause offers Retry and no re-prepare", async () => {
    const failed = createMilestoneRow("m", "Beta", {}, {
      state: "failed",
      error: { code: "github_outcome_unknown", message: "Unknown.", retryable: true },
    });
    const b = backend(invokeMock, proposal([failed]));
    await renderReview(b, { proposer: "gerald" });
    await waitFor(() => expect(screen.getByTestId("map-plan-entry-toggle")).toHaveTextContent("Show review"));
    const { user } = await openSheet();
    const retry = within(detail()).getByRole("button", { name: "Retry" });
    expect(within(detail()).queryByRole("button", { name: /re-prepare/ })).toBeNull();
    await user.click(retry);
    await waitFor(() => expect(callsOf(b, "retry_map_plan_row")).toEqual([{ discussionId: "t1", proposalId: "p1", rowKey: "m" }]));
  });

  it("MPV-FR-NOZO: a milestone change that failed for a temporary cause offers Retry and the re-prepare control", async () => {
    const failed = modifyMilestoneRow("m", 4, "Alpha", [close], {}, {
      state: "failed",
      error: { code: "partial_edit", cause: "github_unavailable", message: "Stopped.", retryable: true },
      progress: { fieldsDone: ["title"], updatedAtAfter: "2026-01-03T00:00:00Z" },
    });
    await renderReview(backend(invokeMock, proposal([failed])), { proposer: "gerald" });
    await waitFor(() => expect(screen.getByTestId("map-plan-entry-toggle")).toHaveTextContent("Show review"));
    await openSheet();
    expect(within(detail()).getByRole("button", { name: "Retry" })).toBeInTheDocument();
    expect(within(detail()).getByRole("button", { name: "Ask @gerald to re-prepare" })).toBeInTheDocument();
  });
  it("MPV-FR-NOZO: a milestone create that failed for a cause a retry cannot get past offers re-prepare and no Retry", async () => {
    const failed = createMilestoneRow("m", "Beta", {}, {
      state: "failed",
      error: { code: "milestone_title_taken", message: "Taken.", retryable: false },
    });
    await renderReview(backend(invokeMock, proposal([failed])), { proposer: "gerald" });
    await waitFor(() => expect(screen.getByTestId("map-plan-entry-toggle")).toHaveTextContent("Show review"));
    await openSheet();
    expect(within(detail()).getByRole("button", { name: "Ask @gerald to re-prepare" })).toBeInTheDocument();
    expect(within(detail()).queryByRole("button", { name: "Retry" })).toBeNull();
  });
});
