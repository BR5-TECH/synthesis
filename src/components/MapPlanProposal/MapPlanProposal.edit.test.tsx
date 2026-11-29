/**
 * The edit of a row in the review sheet (`MPV-map-proposal-review.md` MPV-FR-RWED
 * .. MPV-FR-EDLG). The backend is mocked at `invoke`, so every assertion is about
 * what the surface renders and which operation it sends.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, screen, waitFor, within } from "@testing-library/react";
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

import { logInfo, logWarn } from "../../logging";
import { resetToasts } from "../../state/toasts";
import { createRow, draftRow, modifyRow, proposal, withRow } from "../../test/mapPlanFixtures";
import { backend, CATALOG, callsOf, emit, renderReview, type Backend } from "../../test/mapPlanReviewHarness";
import type { GithubPlanIssueRead, MapPlanProposal, MapPlanRow } from "../../types";

const TITLE_CHANGE = { field: "title", before: "Model serving", after: "Model serving v2" } as const;

const BASE = () =>
  proposal([
    createRow("a", "Alpha issue", {}, { type: "Feature", labels: ["bug"], body: "Old body\n" }),
    modifyRow("m", 18, "Model serving", [TITLE_CHANGE]),
    draftRow("d", "Draft name", "Draft prompt\n"),
  ]);

const ISSUE: GithubPlanIssueRead = {
  issue: {
    number: 18,
    url: "u",
    title: "Model serving",
    body: "Issue body\n",
    issueType: "Feature",
    state: "open",
    closeReason: null,
    milestone: 1,
    milestoneTitle: "M1",
    parent: null,
    subIssues: [],
    labels: ["bug"],
    status: "Backlog",
    blockedBy: [],
    updatedAt: "2026-01-01T00:00:00Z",
  },
  stale: false,
  error: null,
  readAt: null,
};

function wired(p: MapPlanProposal): Backend {
  const b = backend(invokeMock, p);
  b.catalog = CATALOG;
  b.issue = () => Promise.resolve(ISSUE);
  return b;
}

async function openSheet() {
  const user = userEvent.setup();
  await user.click(screen.getByTestId("map-plan-entry-toggle"));
  await screen.findByTestId("pp-sheet");
  return user;
}

const detail = () => screen.getByTestId("pp-detail");
const pick = async (user: ReturnType<typeof userEvent.setup>, title: string) => {
  const nav = screen.getAllByTestId("pp-nav").find((n) => n.textContent?.includes(title));
  if (!nav) throw new Error(`no row ${title}`);
  await user.click(nav);
};
const edit = (name: string) => within(detail()).getByRole("button", { name });
const setText = async (user: ReturnType<typeof userEvent.setup>, box: HTMLElement, text: string) => {
  await user.clear(box);
  if (text !== "") await user.type(box, text);
};
const issueRow = (p: MapPlanProposal, key: string): MapPlanRow => p.rows.find((r) => r.key === key) as MapPlanRow;

beforeEach(() => {
  invokeMock.mockReset();
  listeners.clear();
  resetToasts();
  vi.mocked(logInfo).mockClear();
  vi.mocked(logWarn).mockClear();
});

afterEach(cleanup);

describe("an edit is local (MPV-FR-RWED, MPV-FR-LCDR, MPV-FR-EDMK, MPV-FR-KBCM)", () => {
  it("MPV-FR-LCDR, MPV-FR-EDMK, MPV-FR-KBCM: Enter commits a title, marks the row and the field, and sends nothing", async () => {
    const b = wired(BASE());
    await renderReview(b);
    const user = await openSheet();
    expect(within(detail()).queryByTestId("pp-edited-row")).toBeNull();
    await user.click(edit("Edit title of new issue"));
    const box = screen.getByRole("textbox", { name: "Edit Title of new issue" });
    expect(box).toHaveFocus();
    await setText(user, box, "Secret edited title");
    await user.keyboard("{Enter}");
    expect(within(detail()).getByRole("heading")).toHaveTextContent("Secret edited title");
    expect(within(detail()).getByTestId("pp-edited-row")).toHaveTextContent("Edited");
    expect(within(detail()).getByTestId("pp-edited")).toHaveAttribute("data-field", "title");
    expect(screen.getByTestId("map-plan-announcement")).toHaveTextContent("Alpha issue: edited");
    // The edit goes nowhere: no accept, no write, no other command than the reads.
    const sent = new Set(b.calls.map((c) => c.cmd));
    expect(sent.has("accept_map_plan_row")).toBe(false);
    expect([...sent].every((c) => ["list_map_plan_proposals", "read_map_plan_catalog", "read_github_plan_issue"].includes(c))).toBe(true);
    // MPV-FR-EDLG: the log names the kind and the field, never the text.
    const logged = JSON.stringify(vi.mocked(logInfo).mock.calls);
    expect(logged).toContain("map plan row edited");
    expect(logged).not.toContain("Secret edited title");
  });

  it("MPV-FR-KBCM: leaving the field commits it", async () => {
    await renderReview(wired(BASE()));
    const user = await openSheet();
    await user.click(edit("Edit title of new issue"));
    await setText(user, screen.getByRole("textbox", { name: "Edit Title of new issue" }), "Left title");
    await user.tab();
    expect(within(detail()).getByRole("heading")).toHaveTextContent("Left title");
  });

  it("MPV-FR-KBCM: Escape cancels the field edit and does not close the sheet", async () => {
    await renderReview(wired(BASE()));
    const user = await openSheet();
    await user.click(edit("Edit title of new issue"));
    await setText(user, screen.getByRole("textbox", { name: "Edit Title of new issue" }), "Dropped");
    await user.keyboard("{Escape}");
    expect(screen.getByTestId("pp-sheet")).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Edit Title of new issue" })).toBeNull();
    expect(within(detail()).getByRole("heading")).toHaveTextContent("Alpha issue");
    expect(within(detail()).queryByTestId("pp-edited-row")).toBeNull();
    // The focus is back on the control, and a second Escape closes the sheet.
    expect(edit("Edit title of new issue")).toHaveFocus();
    await user.keyboard("{Escape}");
    expect(screen.queryByTestId("pp-sheet")).toBeNull();
  });

  it("MPV-FR-PCKR, MPV-FR-KBCM: an empty title keeps the old value and says why", async () => {
    await renderReview(wired(BASE()));
    const user = await openSheet();
    await user.click(edit("Edit title of new issue"));
    const box = screen.getByRole("textbox", { name: "Edit Title of new issue" });
    await setText(user, box, "");
    await user.keyboard("{Enter}");
    expect(screen.getByRole("alert")).toHaveTextContent("The title cannot be empty.");
    await user.keyboard("{Escape}");
    expect(within(detail()).getByRole("heading")).toHaveTextContent("Alpha issue");
    expect(within(detail()).queryByTestId("pp-edited-row")).toBeNull();
  });

  it("MPV-FR-EDMK: an edit that equals the value of the agent is no edit", async () => {
    await renderReview(wired(BASE()));
    const user = await openSheet();
    await user.click(edit("Edit title of new issue"));
    await user.keyboard("{Enter}");
    await user.click(edit("Edit title of new issue"));
    await setText(user, screen.getByRole("textbox", { name: "Edit Title of new issue" }), "Other");
    await user.keyboard("{Enter}");
    await user.click(edit("Edit title of new issue"));
    await setText(user, screen.getByRole("textbox", { name: "Edit Title of new issue" }), "Alpha issue");
    await user.keyboard("{Enter}");
    expect(within(detail()).queryByTestId("pp-edited-row")).toBeNull();
    expect(screen.getByTestId("map-plan-announcement")).toHaveTextContent("Alpha issue: edit reverted");
  });

  it("MPV-FR-EDMK: Revert brings back one field, and Revert row brings back the row", async () => {
    await renderReview(wired(BASE()));
    const user = await openSheet();
    await user.click(edit("Edit title of new issue"));
    await setText(user, screen.getByRole("textbox", { name: "Edit Title of new issue" }), "First");
    await user.keyboard("{Enter}");
    await user.click(edit("Edit body of new issue"));
    await setText(user, screen.getByRole("textbox", { name: "Edit body of new issue" }), "Fresh body");
    await user.tab();
    expect(within(detail()).getAllByTestId("pp-edited")).toHaveLength(2);
    await user.click(edit("Revert title of new issue"));
    expect(within(detail()).getByRole("heading")).toHaveTextContent("Alpha issue");
    expect(within(detail()).getAllByTestId("pp-edited")).toHaveLength(1);
    await user.click(within(detail()).getByRole("button", { name: "Revert row" }));
    expect(within(detail()).queryByTestId("pp-edited-row")).toBeNull();
    expect(within(detail()).queryByTestId("pp-edited")).toBeNull();
    expect(within(detail()).queryByRole("button", { name: "Revert row" })).toBeNull();
  });

  it("MPV-FR-LCDR: closing the sheet keeps the edits while the tab lives", async () => {
    await renderReview(wired(BASE()));
    const user = await openSheet();
    await user.click(edit("Edit title of new issue"));
    await setText(user, screen.getByRole("textbox", { name: "Edit Title of new issue" }), "Kept");
    await user.keyboard("{Enter}");
    await user.click(screen.getByRole("button", { name: "Close review" }));
    expect(screen.queryByTestId("pp-sheet")).toBeNull();
    await openSheet();
    expect(within(detail()).getByRole("heading")).toHaveTextContent("Kept");
    expect(within(detail()).getByTestId("pp-edited-row")).toBeInTheDocument();
  });

  it("MPV-FR-RWED: a rejected row is edited after Undo, and an applied or failed row is not editable", async () => {
    const p = proposal([
      createRow("a", "Alpha issue", { state: "rejected" }),
      createRow("b", "Beta issue", { state: "accepted", result: { issueNumber: 7, issueUrl: "u" } }),
      createRow("c", "Gamma issue", { state: "failed", error: { code: "x", message: "bad" } }),
      createRow("w", "Waiting issue"),
    ]);
    const b = wired(p);
    b.reopen = async () => withRow(p, "a", { state: "waiting" });
    await renderReview(b);
    const user = await openSheet();
    for (const title of ["Alpha issue", "Beta issue", "Gamma issue"]) {
      await pick(user, title);
      expect(within(detail()).queryByRole("button", { name: /^Edit / })).toBeNull();
    }
    await pick(user, "Alpha issue");
    await user.click(within(detail()).getByRole("button", { name: "Undo" }));
    await user.click(await within(detail()).findByRole("button", { name: "Edit title of new issue" }));
    expect(screen.getByRole("textbox", { name: "Edit Title of new issue" })).toBeInTheDocument();
  });
});

describe("the fields of each row kind (MPV-FR-FLED, MPV-FR-PCKR, MPV-FR-EDAC)", () => {
  it("MPV-FR-FLED, MPV-FR-PCKR, MPV-FR-EDAC: a new issue edits title, body, Type, milestone, parent, and labels, and Accept sends them", async () => {
    const p = proposal([
      createRow("a", "Alpha issue", {}, { type: "Feature", labels: ["bug"], body: "Old body\n" }),
      createRow("w", "Waiting issue"),
    ]);
    const b = wired(p);
    b.accept = async () => withRow(p, "a", { state: "accepted", result: { issueNumber: 101, issueUrl: "u", editedFields: ["title"] } });
    await renderReview(b);
    const user = await openSheet();
    await user.click(edit("Edit title of new issue"));
    await setText(user, screen.getByRole("textbox", { name: "Edit Title of new issue" }), "New title");
    await user.keyboard("{Enter}");
    await user.click(edit("Edit type of new issue"));
    await user.selectOptions(screen.getByRole("combobox", { name: "Edit Type of new issue" }), "Bug");
    await user.keyboard("{Enter}");
    await user.click(edit("Edit milestone of new issue"));
    await screen.findByRole("option", { name: "M2" });
    await user.selectOptions(screen.getByRole("combobox", { name: "Edit Milestone of new issue" }), "M2");
    await user.keyboard("{Enter}");
    await user.click(edit("Edit parent of new issue"));
    await screen.findByRole("option", { name: "#18 Model serving integration" });
    await user.selectOptions(screen.getByRole("combobox", { name: "Edit Parent of new issue" }), "#18 Model serving integration");
    await user.keyboard("{Enter}");
    await user.click(edit("Edit labels of new issue"));
    await user.click(await screen.findByRole("checkbox", { name: "docs" }));
    await user.keyboard("{Enter}");
    await user.click(edit("Edit body of new issue"));
    await setText(user, screen.getByRole("textbox", { name: "Edit body of new issue" }), "Fresh body");
    await user.tab();
    expect(within(detail()).getAllByTestId("pp-edited")).toHaveLength(6);
    // MPV-FR-ZFDO: the body diff shows the edited body against the old one, typeset.
    expect(within(screen.getByTestId("pp-doc")).getByText("Fresh body")).toBeInTheDocument();
    await user.click(within(detail()).getByRole("button", { name: "Accept" }));
    await vi.waitFor(() => expect(callsOf(b, "accept_map_plan_row")).toHaveLength(1));
    await pick(user, "Alpha issue");
    expect(await within(detail()).findByText("Applied to GitHub")).toBeInTheDocument();
    expect(callsOf(b, "accept_map_plan_row")[0].edits).toEqual({
      title: "New title",
      body: "Fresh body",
      type: "Bug",
      milestone: { number: 2, title: "M2" },
      parent: { issue: 18 },
      labels: ["bug", "docs"],
    });
    // MPV-FR-EDAC: an applied row keeps the Edited mark.
    expect(within(detail()).getByTestId("pp-edited-row")).toBeInTheDocument();
  });

  it("MPV-FR-FLED, MPV-FR-EDDV, MPV-FR-UXHR: a changed issue edits a field that the agent did not change; a close as not planned makes it withdrawn", async () => {
    const p = BASE();
    const b = wired(p);
    await renderReview(b);
    const user = await openSheet();
    await pick(user, "Model serving");
    expect(within(detail()).getByText("changed")).toBeInTheDocument();
    await user.click(edit("Edit type of #18"));
    await user.selectOptions(await screen.findByRole("combobox", { name: "Edit Type of #18" }), "Bug");
    await user.keyboard("{Enter}");
    await user.click(edit("Edit status of #18"));
    await user.selectOptions(await screen.findByRole("combobox", { name: "Edit Status of #18" }), "Done");
    await user.keyboard("{Enter}");
    await user.click(edit("Edit state of #18"));
    await user.selectOptions(screen.getByRole("combobox", { name: "Edit State of #18" }), "closed as not planned");
    await user.keyboard("{Enter}");
    await user.click(edit("Edit labels of #18"));
    const add = await screen.findByRole("group", { name: "Labels to add" });
    await user.click(within(add).getByRole("checkbox", { name: "docs" }));
    await user.click(within(screen.getByRole("group", { name: "Labels to remove" })).getByRole("checkbox", { name: "bug" }));
    await user.keyboard("{Enter}");
    // MPV-FR-EDDV: the badge, the field changes, and the summary read the edited values.
    expect(within(detail()).getByText("withdrawn")).toBeInTheDocument();
    expect(within(screen.getByTestId("pp-sheet")).getByText(/1 withdrawn/)).toBeInTheDocument();
    expect(within(detail()).getByText("closed as not planned")).toBeInTheDocument();
    await user.click(within(detail()).getByRole("button", { name: "Accept: closed as not planned" }));
    expect(callsOf(b, "accept_map_plan_row")[0].edits).toEqual({
      type: "Bug",
      status: "Done",
      close: "not_planned",
      labelsAdd: ["docs"],
      labelsRemove: ["bug"],
    });
  });

  it("MPV-FR-FLED, MPV-FR-EDAC: a changed issue edits its title and its body against the issue as it is now", async () => {
    const b = wired(BASE());
    await renderReview(b);
    const user = await openSheet();
    await pick(user, "Model serving");
    await user.click(edit("Edit title of #18"));
    await setText(user, screen.getByRole("textbox", { name: "Edit Title of #18" }), "Better title");
    await user.keyboard("{Enter}");
    await user.click(edit("Edit body of #18"));
    const area = screen.getByRole("textbox", { name: "Edit body of #18" });
    await setText(user, area, "Issue body changed");
    await user.tab();
    expect(within(detail()).getByTestId("pp-doc")).toHaveTextContent("Issue body changed");
    // The old title shows struck through beside the new one.
    expect(within(detail()).getAllByText("Model serving").length).toBeGreaterThan(0);
    await user.click(within(detail()).getByRole("button", { name: "Accept" }));
    expect(callsOf(b, "accept_map_plan_row")[0].edits).toEqual({ title: "Better title", body: "Issue body changed" });
  });

  it("MPV-FR-FLED, MPV-FR-EDAC: a new change edits its name and its prompt", async () => {
    const b = wired(BASE());
    await renderReview(b);
    const user = await openSheet();
    await pick(user, "Draft name");
    await user.click(edit("Edit name of new change"));
    await setText(user, screen.getByRole("textbox", { name: "Edit Name of new change" }), "Better name");
    await user.keyboard("{Enter}");
    await user.click(edit("Edit prompt of new change"));
    await setText(user, screen.getByRole("textbox", { name: "Edit prompt of new change" }), "Better prompt");
    await user.tab();
    await user.click(within(detail()).getByRole("button", { name: "Accept" }));
    expect(callsOf(b, "accept_map_plan_row")[0].edits).toEqual({ name: "Better name", prompt: "Better prompt" });
  });

  it("MPV-FR-PCKR: the pickers are disabled and say why where the catalog cannot be read", async () => {
    const b = wired(BASE());
    b.catalog = undefined;
    await renderReview(b);
    const user = await openSheet();
    await user.click(edit("Edit milestone of new issue"));
    await screen.findByRole("combobox", { name: "Edit Milestone of new issue" });
    await user.keyboard("{Escape}");
    expect(await within(detail()).findByRole("button", { name: "Edit milestone of new issue" })).toBeDisabled();
  });
});

describe("derived state (MPV-FR-EDDV, MPV-FR-NCHG)", () => {
  it("MPV-FR-EDDV, MPV-FR-FUQG: an edited parent that waits blocks the row and its Accept", async () => {
    const p = proposal([createRow("p", "Parent issue"), createRow("c", "Child issue")]);
    await renderReview(wired(p));
    const user = await openSheet();
    await pick(user, "Child issue");
    await user.click(edit("Edit parent of new issue"));
    await screen.findByRole("option", { name: "new: Parent issue" });
    await user.selectOptions(screen.getByRole("combobox", { name: "Edit Parent of new issue" }), "new: Parent issue");
    await user.keyboard("{Enter}");
    expect(within(detail()).getByText("Waiting for its parent: Parent issue")).toBeInTheDocument();
    expect(within(detail()).getByRole("button", { name: "Accept" })).toBeDisabled();
    await user.click(within(detail()).getByRole("button", { name: "Revert row" }));
    expect(within(detail()).getByRole("button", { name: "Accept" })).toBeEnabled();
  });

  it("MPV-FR-NCHG, MPR-FR-GKOL, MPV-FR-EDAC: a changed issue with no field left can be accepted, and shows No change applied", async () => {
    const p = BASE();
    const b = wired(p);
    b.accept = async () =>
      withRow(p, "m", { state: "accepted", result: { issueNumber: 18, appliedChanges: [], editedFields: ["title"] } });
    await renderReview(b);
    const user = await openSheet();
    await pick(user, "Model serving");
    await user.click(edit("Edit title of #18"));
    await setText(user, screen.getByRole("textbox", { name: "Edit Title of #18" }), "Model serving");
    await user.keyboard("{Enter}");
    expect(within(detail()).getByTestId("pp-no-change")).toBeInTheDocument();
    expect(within(detail()).queryByTestId("pp-fields")).toBeNull();
    await user.click(within(detail()).getByRole("button", { name: "Accept" }));
    await vi.waitFor(() => expect(callsOf(b, "accept_map_plan_row")).toHaveLength(1));
    await pick(user, "Model serving");
    expect(await within(detail()).findByTestId("pp-no-change-applied")).toHaveTextContent("No change applied");
    expect(within(detail()).getByTestId("pp-edited-row")).toBeInTheDocument();
    expect(callsOf(b, "accept_map_plan_row")[0].edits).toEqual({ title: "Model serving" });
  });
});

describe("decisions with edits (MPV-FR-EDAC, MPV-FR-TWSY, MPV-FR-QOPR)", () => {
  it("MPV-FR-EDAC: a refusal changes no row, shows beside the row, and keeps the draft", async () => {
    const b = wired(BASE());
    b.accept = () => Promise.reject({ code: "field_invalid", message: "The edit of title is not valid: the title is empty." });
    await renderReview(b);
    const user = await openSheet();
    await user.click(edit("Edit title of new issue"));
    await setText(user, screen.getByRole("textbox", { name: "Edit Title of new issue" }), "Draft kept");
    await user.keyboard("{Enter}");
    await user.click(within(detail()).getByRole("button", { name: "Accept" }));
    expect(await within(detail()).findByText(/The edit of title is not valid/)).toBeInTheDocument();
    expect(within(detail()).getByTestId("pp-status")).toHaveTextContent("pending");
    expect(within(detail()).getByTestId("pp-edited-row")).toBeInTheDocument();
    expect(within(detail()).getByRole("heading")).toHaveTextContent("Draft kept");
    expect(within(detail()).getByRole("button", { name: "Accept" })).toBeEnabled();
  });

  it("MPV-FR-EDAC, MPV-FR-WQKV: an edited row that fails on GitHub drops its edit and shows the failure", async () => {
    const p = BASE();
    const b = wired(p);
    b.accept = async () =>
      withRow(p, "a", { state: "failed", error: { code: "changed_on_tracker", message: "changed" } });
    await renderReview(b);
    const user = await openSheet();
    await user.click(edit("Edit title of new issue"));
    await setText(user, screen.getByRole("textbox", { name: "Edit Title of new issue" }), "Edited");
    await user.keyboard("{Enter}");
    await user.click(within(detail()).getByRole("button", { name: "Accept" }));
    await vi.waitFor(() => expect(callsOf(b, "accept_map_plan_row")).toHaveLength(1));
    await pick(user, "Alpha issue");
    expect(await within(detail()).findByTestId("pp-failure")).toHaveTextContent("changed after it was read");
    expect(within(detail()).queryByTestId("pp-edited-row")).toBeNull();
  });

  it("MPV-FR-EDAC: Reject drops the edit, and Undo shows the row as the agent proposed it", async () => {
    const p = BASE();
    const b = wired(p);
    b.reject = async () => withRow(p, "a", { state: "rejected" });
    b.reopen = async () => p;
    await renderReview(b);
    const user = await openSheet();
    await user.click(edit("Edit title of new issue"));
    await setText(user, screen.getByRole("textbox", { name: "Edit Title of new issue" }), "Dropped soon");
    await user.keyboard("{Enter}");
    await user.click(within(detail()).getByRole("button", { name: "Reject" }));
    await pick(user, "Alpha issue");
    await user.click(await within(detail()).findByRole("button", { name: "Undo" }));
    expect(await within(detail()).findByRole("heading")).toHaveTextContent("Alpha issue");
    expect(within(detail()).queryByTestId("pp-edited-row")).toBeNull();
    expect(callsOf(b, "reject_map_plan_row")[0]).toEqual({ discussionId: "t1", proposalId: "p1", rowKey: "a" });
  });

  it("MPV-FR-TWSY, MPV-FR-EDAC: Accept all sends each row with its own edits", async () => {
    const p = proposal([createRow("a", "Alpha issue"), draftRow("d", "Draft name", "Draft prompt\n"), createRow("z", "Zeta issue")]);
    const b = wired(p);
    await renderReview(b);
    const user = await openSheet();
    await user.click(edit("Edit title of new issue"));
    await setText(user, screen.getByRole("textbox", { name: "Edit Title of new issue" }), "Alpha two");
    await user.keyboard("{Enter}");
    await pick(user, "Draft name");
    await user.click(edit("Edit name of new change"));
    await setText(user, screen.getByRole("textbox", { name: "Edit Name of new change" }), "Draft two");
    await user.keyboard("{Enter}");
    await user.click(screen.getByRole("button", { name: "Accept all" }));
    await vi.waitFor(() => expect(callsOf(b, "accept_map_plan_row")).toHaveLength(3));
    expect(callsOf(b, "accept_map_plan_row").map((c) => [c.rowKey, c.edits])).toEqual([
      ["a", { title: "Alpha two" }],
      ["d", { name: "Draft two" }],
      ["z", undefined],
    ]);
  });
});

describe("an update of the agent (MPV-FR-UPDS, MPV-FR-GRTP)", () => {
  const changedA = (p: MapPlanProposal) => withRow(p, "a", { fields: { title: "Agent new title", labels: [] } } as Partial<MapPlanRow>);

  it("MPV-FR-UPDS: an update of an edited row discards the edit, redraws the row, and says so; another row keeps its edit", async () => {
    const p = BASE();
    const b = wired(p);
    await renderReview(b);
    const user = await openSheet();
    await pick(user, "Model serving");
    await user.click(edit("Edit title of #18"));
    await setText(user, screen.getByRole("textbox", { name: "Edit Title of #18" }), "Kept edit");
    await user.keyboard("{Enter}");
    await pick(user, "Alpha issue");
    await user.click(edit("Edit title of new issue"));
    await setText(user, screen.getByRole("textbox", { name: "Edit Title of new issue" }), "Lost edit");
    await user.keyboard("{Enter}");
    b.proposal = changedA(p);
    emit(listeners, "map-plan-proposals-changed", { discussionId: "t1" });
    const notice = await within(detail()).findByTestId("pp-discarded");
    expect(notice).toHaveTextContent("your edit was discarded");
    expect(notice).toHaveAttribute("role", "status");
    await waitFor(() => expect(within(detail()).getByRole("heading")).toHaveTextContent("Agent new title"));
    expect(within(detail()).queryByTestId("pp-edited-row")).toBeNull();
    await waitFor(() =>
      expect(screen.getByTestId("map-plan-announcement")).toHaveTextContent("your edit was discarded"),
    );
    await pick(user, "Model serving");
    expect(within(detail()).getByTestId("pp-edited-row")).toBeInTheDocument();
    expect(JSON.stringify(vi.mocked(logInfo).mock.calls)).toContain("map plan row edit discarded");
  });

  it("MPV-FR-GRTP, MPV-FR-UPDS: the redraw keeps the focus and the text of a field in edit on another row", async () => {
    const p = BASE();
    const b = wired(p);
    await renderReview(b);
    const user = await openSheet();
    await pick(user, "Model serving");
    await user.click(edit("Edit title of #18"));
    const box = screen.getByRole("textbox", { name: "Edit Title of #18" });
    await setText(user, box, "Half typed");
    b.proposal = changedA(p);
    emit(listeners, "map-plan-proposals-changed", { discussionId: "t1" });
    await screen.findAllByTestId("pp-nav");
    await vi.waitFor(() => expect(screen.getAllByTestId("pp-nav")[0]).toHaveTextContent("Agent new title"));
    const again = screen.getByRole("textbox", { name: "Edit Title of #18" });
    expect(again).toBe(box);
    expect(again).toHaveValue("Half typed");
    expect(again).toHaveFocus();
  });
});

describe("review fixes (MPV-FR-CCDM, MPV-FR-PCKR, MPV-FR-GRTP, MPV-FR-EDAC)", () => {
  it("MPV-FR-CCDM: a changed issue with only a title change shows the title before and after, with no edit made", async () => {
    const b = wired(BASE());
    await renderReview(b);
    const user = await openSheet();
    await pick(user, "Model serving");
    const grid = within(detail()).getByTestId("pp-fields");
    expect(grid).toHaveTextContent("Title");
    expect(grid).toHaveTextContent("Model serving");
    expect(grid).toHaveTextContent("Model serving v2");
  });

  it("MPR-FR-EDVL: the Type picker of a changed issue has no none choice", async () => {
    const b = wired(BASE());
    await renderReview(b);
    const user = await openSheet();
    await pick(user, "Model serving");
    await user.click(edit("Edit type of #18"));
    const picker = await screen.findByRole("combobox", { name: "Edit Type of #18" });
    expect(within(picker).queryByRole("option", { name: "none" })).toBeNull();
    expect(within(picker).getByRole("option", { name: "Bug" })).toBeInTheDocument();
    await user.keyboard("{Escape}");
    await pick(user, "Alpha issue");
    await user.click(edit("Edit type of new issue"));
    const own = await screen.findByRole("combobox", { name: "Edit Type of new issue" });
    expect(within(own).getByRole("option", { name: "none" })).toBeInTheDocument();
  });

  it("MPV-FR-PCKR: the parent picker of a changed issue leaves out the descendants of the issue and the new rows under it", async () => {
    const p = proposal([
      createRow("under", "Under eighteen", {}, { parent: { issue: 18 } }),
      createRow("deeper", "Deeper new issue", {}, { parent: { row: "under" } }),
      createRow("free", "Free new issue"),
      modifyRow("m", 18, "Model serving", [TITLE_CHANGE]),
    ]);
    const b = wired(p);
    b.catalog = {
      ...CATALOG,
      issues: [
        { number: 11, title: "Child of eighteen", parent: 18 },
        { number: 12, title: "Grandchild of eighteen", parent: 11 },
        { number: 18, title: "Model serving", parent: null },
        { number: 20, title: "Unrelated", parent: null },
      ],
    };
    await renderReview(b);
    const user = await openSheet();
    await pick(user, "Model serving");
    await user.click(edit("Edit parent of #18"));
    const picker = await screen.findByRole("combobox", { name: "Edit Parent of #18" });
    expect(within(picker).getByRole("option", { name: "#20 Unrelated" })).toBeInTheDocument();
    expect(within(picker).getByRole("option", { name: "new: Free new issue" })).toBeInTheDocument();
    expect(within(picker).queryByRole("option", { name: /Child of eighteen/ })).toBeNull();
    expect(within(picker).queryByRole("option", { name: /Grandchild of eighteen/ })).toBeNull();
    expect(within(picker).queryByRole("option", { name: "#18 Model serving" })).toBeNull();
    expect(within(picker).queryByRole("option", { name: "new: Under eighteen" })).toBeNull();
    expect(within(picker).queryByRole("option", { name: "new: Deeper new issue" })).toBeNull();
  });

  it("MPV-FR-GRTP: the read of the issue that arrives after typing does not drop the typed text", async () => {
    const b = wired(BASE());
    let resolve: (read: GithubPlanIssueRead) => void = () => undefined;
    b.issue = () => new Promise<GithubPlanIssueRead>((done) => (resolve = done));
    await renderReview(b);
    const user = await openSheet();
    await pick(user, "Model serving");
    await user.click(edit("Edit body of #18"));
    const area = screen.getByRole("textbox", { name: "Edit body of #18" });
    await user.type(area, "typed first");
    await act(async () => {
      resolve(ISSUE);
    });
    const again = screen.getByRole("textbox", { name: "Edit body of #18" });
    expect(again).toBe(area);
    expect(again).toHaveValue("typed first");
  });

  it("MPV-FR-UPDS: the withdraw of an edited row is announced, and the log names the row kind", async () => {
    const p = BASE();
    const b = wired(p);
    await renderReview(b);
    const user = await openSheet();
    await pick(user, "Model serving");
    await user.click(edit("Edit title of #18"));
    await setText(user, screen.getByRole("textbox", { name: "Edit Title of #18" }), "Lost edit");
    await user.keyboard("{Enter}");
    b.proposal = { ...p, rows: p.rows.filter((r) => r.key !== "m") };
    emit(listeners, "map-plan-proposals-changed", { discussionId: "t1" });
    await waitFor(() =>
      expect(screen.getByTestId("map-plan-announcement")).toHaveTextContent(
        "the agent withdrew this row, so your edit was discarded",
      ),
    );
    await waitFor(() =>
      expect(vi.mocked(logInfo).mock.calls).toContainEqual([
        ["frontend"],
        "map plan row edit discarded",
        { rowKind: "modify_issue" },
      ]),
    );
  });
});
