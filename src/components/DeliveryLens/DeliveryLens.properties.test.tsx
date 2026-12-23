/**
 * The property rows of the issue view and the status control of a card, in a
 * GitHub plan (`../../../specifications/ui/MIV-map-issue-view.md` MIV-FR-KKWN
 * .. MIV-FR-ODWE; `DBR-delivery-board.md` DBR-FR-EGPC, DBR-FR-BIEZ).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../../test/flowMocks")).invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../../test/flowMocks")).listen,
}));

import { resetLogBufferForTest } from "../../logging";
import { resetToasts, visibleToasts } from "../../state/toasts";
import type { TrackerFacts } from "../../types";
import { patchedFacts } from "../../state/delivery/propertyEdits";
import { callsOf } from "../../test/flowCanvasHarness";
import { clickItem, issueView, itemEl, openPicker, pick, queryIssueView } from "../../test/flowFixtures";
import { resetListeners } from "../../test/flowMocks";
import { blocks, item, plan } from "../../test/flowPlanFixtures";
import {
  clearLensStores,
  deliveryBackend,
  fileSource,
  githubAnswer,
  githubSource,
  issueFacts,
  issueRead,
  milestoneFacts,
  renderLens,
  settle,
  type DeliveryBackend,
} from "../../test/deliveryLensHarness";

const DOC = plan(
  [
    item("m1", "milestone"),
    item("t1", "task", { parentId: "m1" }),
    item("t2", "task", { parentId: "m1" }),
    item("t3", "task"),
    item("t4", "task"),
  ],
  [blocks("e1", "t1", "t2"), blocks("e2", "t2", "t3")],
);
const CATALOG = {
  milestones: [],
  types: ["Task"],
  statuses: ["Backlog", "Ready", "In progress"],
  labels: ["core", "ui-ux"],
  assignees: ["ada", "mira"],
  issues: [],
};

let b: DeliveryBackend;
let tracker: TrackerFacts[];

beforeEach(() => {
  resetLogBufferForTest();
  resetToasts();
  resetListeners();
  tracker = [
    milestoneFacts("m1", 3),
    issueFacts("t1", 164, { status: "Backlog", labels: ["core"], milestoneItemId: "m1" }),
    issueFacts("t2", 165, { status: "Backlog" }),
    issueFacts("t3", 166),
    issueFacts("t4", 167, { status: null }),
  ];
  b = deliveryBackend(DOC, githubAnswer(DOC));
  b.plan = () => githubAnswer(DOC, { tracker });
  // GitHub takes each edit, and the answer holds it.
  b.apply = (edit) => {
    tracker = tracker.map((t) => patchedFacts(t, edit as never));
    return githubAnswer(DOC, { tracker });
  };
  b.issue = (n) => {
    const facts = tracker.find((t) => t.ref.number === n)!;
    return issueRead(n, { status: facts.status, updatedAt: facts.updatedAt });
  };
  b.on.read_map_plan_catalog = () => CATALOG;
});

afterEach(() => {
  cleanup();
  clearLensStores();
});

async function open(id: string | null = "t1") {
  const r = await renderLens({ source: async () => githubSource() });
  await screen.findByTestId("flow-item-t1");
  await settle();
  if (id) {
    clickItem(id);
    await screen.findByTestId("map-issue-view");
    await settle();
  }
  return r;
}

const sent = () => callsOf(b, "apply_github_delivery_edit") as { edit: Record<string, unknown>; seen?: unknown }[];
const row = (field: string) => within(issueView()).getByTestId(`miv-field-${field}`);
const picker = () => screen.queryByTestId("property-picker");
/** The options of the open picker, once its list is here. */
const options = async () => (await within(picker()!).findAllByRole("option")).map((o) => o.textContent);

describe("changes of a property (MIV-FR-VRXV, MIV-FR-AAXE, MIV-FR-UBZD)", () => {
  it("MIV-FR-VRXV, MIV-FR-UBZD: the status takes the options of the tracker, shows at once, and reaches the tracker and the card", async () => {
    let land!: () => void;
    const apply = b.apply;
    b.apply = (edit) => new Promise((resolve) => (land = () => resolve(apply(edit))));
    await open();
    openPicker("Status");
    expect(await options()).toEqual(["backlog", "ready", "in progress"]);
    pick("ready");
    expect(picker()).toBeNull();
    expect(row("status")).toHaveTextContent("ready");
    expect(row("status")).toHaveTextContent("saving");
    expect(within(itemEl("t1")).getByTestId("flow-card-status")).toHaveTextContent("ready");
    await waitFor(() => expect(sent()).toHaveLength(1));
    expect(sent()[0]).toMatchObject({ edit: { kind: "set_status", itemId: "t1", status: "Ready" }, seen: { value: "Backlog" } });
    land();
    await waitFor(() => expect(row("status")).toHaveTextContent("saved"));
    expect(row("status")).toHaveTextContent("ready");
  });

  it.each([
    [{ status: "Ready", approves: true, startsRun: true }, "approves, and starts a run"],
    [{ status: "Ready", approves: true, startsRun: false }, "approves"],
    [{ status: "Ready", approves: false, startsRun: false }, ""],
  ])("MIV-FR-ZFFS: the option of the Ready status says what it does (%o)", async (effect, note) => {
    b.on.get_ready_effect = () => effect;
    await open();
    openPicker("Status");
    await waitFor(async () => expect(await options()).toEqual(["backlog", `ready${note}`, "in progress"]));
    expect(callsOf(b, "get_ready_effect")).toEqual([{ itemId: "t1" }]);
  });

  it("MIV-FR-ZFFS, MIV-FR-KRIW: Ready again approves an item that is Ready; a refused approval keeps the status and says why", async () => {
    tracker = tracker.map((t) => (t.itemId === "t1" ? { ...t, status: "Ready" } : t));
    b.on.get_ready_effect = () => ({ status: "Ready", approves: true, startsRun: false });
    b.apply = () => ({
      ...githubAnswer(DOC, { tracker }),
      approvalError: { code: "no_change_request", message: "The item has no change request." },
    });
    await open();
    openPicker("Status");
    fireEvent.click(await screen.findByRole("option", { name: /ready.*approves/ }));
    expect(await within(row("status")).findByRole("alert")).toHaveTextContent(
      "The status is saved. The item is not approved: The item has no change request.",
    );
    expect(sent()).toHaveLength(1);
    expect(row("status")).toHaveTextContent("ready");
    expect(within(row("status")).queryByRole("button", { name: "Retry" })).toBeNull();
  });

  it.each([
    ["Assignees", "ada", { kind: "set_assignees", add: ["ada"], remove: [] }, "ada"],
    ["Labels", "ui-ux", { kind: "set_labels", add: ["ui-ux"], remove: [] }, "ui-ux"],
    ["Labels", "core", { kind: "set_labels", add: [], remove: ["core"] }, "Add label…"],
  ])("MIV-FR-AAXE: a choice of %s (%s) applies at once, and the picker stays open", async (name, option, edit, text) => {
    await open();
    openPicker(name);
    await screen.findByRole("option", { name: option });
    pick(option);
    expect(picker()).not.toBeNull();
    await waitFor(() => expect(sent().map((c) => c.edit)).toEqual([expect.objectContaining({ itemId: "t1", ...edit })]));
    expect(sent()[0].seen).toEqual({ value: null });
    expect(row(name.toLowerCase())).toHaveTextContent(text);
  });

  it("MIV-FR-AAXE: the milestone can go away", async () => {
    await open();
    openPicker("Milestone");
    pick("No milestone");
    expect(row("milestone")).toHaveTextContent("Set milestone…");
    await waitFor(() => expect(sent()).toHaveLength(1));
    expect(sent()[0]).toMatchObject({ edit: { kind: "set_milestone", milestoneId: null }, seen: { value: "m1" } });
  });

  it("MIV-FR-XAKT: a filter that names no label offers to create it; one that differs in case alone does not", async () => {
    await open();
    openPicker("Labels");
    const field = screen.getByRole("combobox", { name: "Filter or create a label" });
    expect(field).toHaveFocus();
    await screen.findByRole("option", { name: "core" });
    await userEvent.type(field, "CORE");
    expect(await options()).toEqual(["core"]);
    await userEvent.clear(field);
    await userEvent.type(field, "spec-debt");
    expect(await options()).toEqual(['Create label "spec-debt"']);
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(sent().map((c) => c.edit)).toEqual([expect.objectContaining({ kind: "create_label", name: "spec-debt" })]));
    expect(row("labels")).toHaveTextContent("corespec-debt");
  });

  it("MIV-FR-VRSS: a blocker is an edge of the plan; a cycle changes nothing and the row says why", async () => {
    await open();
    openPicker("Blocked by");
    pick(/T4/);
    await waitFor(() => expect(sent()).toHaveLength(1));
    expect(sent()[0]).toMatchObject({ edit: { kind: "add_edge", from: "t4", to: "t1", type: "blocks" }, seen: { value: null } });
    pick(/T3/);
    expect(await within(row("blocked")).findByRole("alert")).toHaveTextContent(/T1.*T2.*T3/);
    expect(sent()).toHaveLength(1);
  });

  it("MIV-FR-AAXE: the arrow keys and Enter choose, and Escape closes the picker alone and gives the focus back", async () => {
    await open();
    const button = within(issueView()).getByRole("button", { name: /^Status: / });
    fireEvent.click(button);
    await options();
    await userEvent.keyboard("{ArrowDown}{Enter}");
    await waitFor(() => expect(sent()[0]?.edit).toMatchObject({ status: "Ready" }));
    expect(button).toHaveFocus();
    fireEvent.click(button);
    await userEvent.keyboard("{Escape}");
    expect(picker()).toBeNull();
    expect(issueView()).toBeInTheDocument();
    expect(button).toHaveFocus();
    fireEvent.click(button);
    fireEvent.pointerDown(document.body);
    expect(picker()).toBeNull();
  });

  it("MIV-FR-VRXV: a list that could not be read says so, and Retry reads it", async () => {
    b.on.read_map_plan_catalog = () => Promise.reject({ code: "github_unreachable", message: "x" });
    await open();
    openPicker("Status");
    expect(await within(picker()!).findByRole("alert")).toHaveTextContent("could not be read");
    b.on.read_map_plan_catalog = () => CATALOG;
    fireEvent.click(within(picker()!).getByRole("button", { name: "Retry" }));
    expect(await screen.findByRole("option", { name: "ready" })).toBeInTheDocument();
  });

  it("MIV-FR-KKWN: an empty property names its action, and the derived status of a Flow file opens no picker and names no GitHub", async () => {
    await open("t4");
    expect(row("status")).toHaveTextContent("Set status…");
    expect(row("assignees")).toHaveTextContent("Assign…");
    expect(row("blocked")).toHaveTextContent("Nothing");
    cleanup();
    clearLensStores();
    b.delivery = { items: [{ itemId: "t1", state: "not_started", blocked: false, blockedBy: [], draft: null, run: null }] } as never;
    await renderLens({ source: async () => fileSource("plans/release.flow") });
    await screen.findByTestId("flow-item-t1");
    clickItem("t1");
    await within(await screen.findByTestId("map-issue-view")).findByTestId("miv-field-status");
    expect(within(issueView()).queryByRole("button", { name: /^Status: / })).toBeNull();
    openPicker("Kind");
    pick("Defect");
    expect(row("kind")).toHaveTextContent("Defect");
    expect(issueView()).not.toHaveTextContent("GitHub");
    expect(sent()).toHaveLength(0);
  });
});

describe("a change that does not land (MIV-FR-YFKK, MIV-FR-EVBM, MIV-FR-QJDF)", () => {
  it("MIV-FR-YFKK: a refusal brings the old value back with the reason, and Retry sends the change again", async () => {
    const apply = b.apply;
    b.apply = () => Promise.reject({ code: "github_unreachable", message: "GitHub is unreachable." });
    await open();
    openPicker("Status");
    await options();
    pick("ready");
    const problem = await within(row("status")).findByTestId("property-problem-status");
    expect(problem).toHaveTextContent("Status is not saved. GitHub is unreachable.");
    expect(within(issueView()).getByRole("button", { name: "Status: backlog. Change" })).toBeInTheDocument();
    b.apply = apply;
    fireEvent.click(within(row("status")).getByRole("button", { name: "Retry" }));
    await waitFor(() => expect(row("status")).toHaveTextContent("ready"));
    await waitFor(() => expect(screen.queryByTestId("property-problem-status")).toBeNull());
  });

  it("MIV-FR-YFKK, MIV-FR-XAKT: a success after a refused change of the same set does not hide the refusal, and Retry sends the refused one", async () => {
    const apply = b.apply;
    b.apply = (edit) =>
      (edit.add as string[])[0] === "ui-ux" ? Promise.reject({ code: "github_unreachable", message: "GitHub is unreachable." }) : apply(edit);
    b.on.read_map_plan_catalog = () => ({ ...CATALOG, labels: ["core", "ui-ux", "docs"] });
    await open();
    openPicker("Labels");
    await screen.findByRole("option", { name: "ui-ux" });
    pick("ui-ux");
    pick("docs");
    await waitFor(() => expect(sent()).toHaveLength(2));
    await waitFor(() => expect(row("labels")).toHaveTextContent("Labels are not saved. GitHub is unreachable."));
    expect(row("labels")).toHaveTextContent("docs");
    // A later change of another label does not hide the refusal.
    pick("core");
    await waitFor(() => expect(sent()).toHaveLength(3));
    await waitFor(() => expect(row("labels")).toHaveTextContent("Labels are not saved."));
    expect(within(issueView()).getByTestId("miv-save-state")).toHaveTextContent("Not saved: labels");
    b.apply = apply;
    fireEvent.click(within(row("labels")).getByRole("button", { name: "Retry" }));
    await waitFor(() => expect(sent()).toHaveLength(4));
    expect(sent()[3].edit).toMatchObject({ add: ["ui-ux"], remove: [] });
    await waitFor(() => expect(screen.queryByTestId("property-problem-labels")).toBeNull());
  });

  it("MIV-FR-XAKT: a label that could not be created is offered as a new one again", async () => {
    b.apply = () => Promise.reject({ code: "github_unreachable", message: "x" });
    await open();
    openPicker("Labels");
    await screen.findByRole("option", { name: "core" });
    const field = screen.getByRole("combobox", { name: "Filter or create a label" });
    await userEvent.type(field, "spec-debt{Enter}");
    await screen.findByTestId("property-problem-labels");
    await userEvent.type(field, "spec-debt");
    expect(await options()).toEqual(['Create label "spec-debt"']);
  });

  it("MIV-FR-YFKK: a refusal that lands after the view closed shows as a toast, and its Retry sends the change", async () => {
    const apply = b.apply;
    let refuse!: () => void;
    b.apply = () => new Promise((_, reject) => (refuse = () => reject({ code: "github_unreachable", message: "GitHub is unreachable." })));
    await open();
    openPicker("Milestone");
    pick("No milestone");
    await waitFor(() => expect(sent()).toHaveLength(1));
    fireEvent.click(within(issueView()).getByRole("button", { name: "Close" }));
    await waitFor(() => expect(queryIssueView()).toBeNull());
    refuse();
    await waitFor(() =>
      expect(visibleToasts()).toEqual([
        expect.objectContaining({ title: "The milestone of T1 is not saved", body: "GitHub is unreachable." }),
      ]),
    );
    b.apply = apply;
    act(() => visibleToasts()[0].link!.onActivate());
    await waitFor(() => expect(sent()).toHaveLength(2));
    await waitFor(() => expect(visibleToasts()).toEqual([]));
  });

  it("MIV-FR-QJDF: a card and the title state that the token cannot write", async () => {
    b.apply = () => Promise.reject({ code: "github_write_forbidden", message: "x" });
    await open();
    fireEvent.click(within(itemEl("t2")).getByTestId("card-status-control"));
    await options();
    pick("ready");
    const card = await within(itemEl("t2")).findByRole("alert");
    await waitFor(() => expect(itemEl("t2")).toHaveFocus());
    expect(card).toHaveTextContent("Status is not saved. This token cannot write to GitHub.");
    expect(within(card).getByRole("button", { name: "Change token…" })).toBeInTheDocument();
  });

  it("MIV-FR-YFKK: a refused status shows as a toast where the card of the item is not on the map", async () => {
    let refuse!: () => void;
    b.apply = () => new Promise((_, reject) => (refuse = () => reject({ code: "github_unreachable", message: "x" })));
    await open();
    openPicker("Status");
    await options();
    pick("ready");
    await waitFor(() => expect(sent()).toHaveLength(1));
    fireEvent.click(within(issueView()).getByRole("button", { name: "Close" }));
    fireEvent.click(await screen.findByRole("button", { name: /^Collapse M1/ }));
    await waitFor(() => expect(screen.queryByTestId("flow-item-t1")).toBeNull());
    refuse();
    await waitFor(() => expect(visibleToasts().map((t) => t.title)).toEqual(["The status of T1 is not saved"]));
  });

  it("MIV-FR-AAXE: a press on an option with the mouse leaves the focus in the picker, so Escape closes it", async () => {
    await open();
    openPicker("Labels");
    await userEvent.click(await screen.findByRole("option", { name: "ui-ux" }));
    expect(screen.getByRole("combobox", { name: "Filter or create a label" })).toHaveFocus();
    await userEvent.keyboard("{Escape}");
    expect(picker()).toBeNull();
  });

  it.each([
    ["Keep GitHub", 1, "in progress"],
    ["Set ready", 2, "ready"],
  ])("MIV-FR-EVBM: a value that changed on GitHub shows with both choices; %s", async (choice, edits, value) => {
    const apply = b.apply;
    b.apply = () => {
      tracker = tracker.map((t) => (t.itemId === "t1" ? { ...t, status: "In progress" } : t));
      return Promise.reject({ code: "changed_on_tracker", message: "x", conflict: { current: "In progress" } });
    };
    await open();
    openPicker("Status");
    await options();
    pick("ready");
    const problem = await within(row("status")).findByTestId("property-problem-status");
    expect(problem).toHaveTextContent("GitHub has in progress.");
    b.apply = apply;
    fireEvent.click(within(problem).getByRole("button", { name: choice }));
    await waitFor(() => expect(row("status")).toHaveTextContent(value));
    await settle();
    expect(sent()).toHaveLength(edits);
    if (edits === 2) expect(sent()[1]).toMatchObject({ edit: { status: "Ready" }, seen: { value: "In progress" } });
    expect(screen.queryByTestId("property-problem-status")).toBeNull();
  });

  it("MIV-FR-QJDF: a token that cannot write closes the pickers of the tracker, with one line and Change token…, until the next read of GitHub", async () => {
    b.apply = () => Promise.reject({ code: "github_write_forbidden", message: "x" });
    const r = await open();
    openPicker("Status");
    await options();
    pick("ready");
    const line = await within(issueView()).findByTestId("properties-read-only");
    expect(row("status")).toHaveTextContent("backlog");
    for (const name of [/^Status: /, /^Labels: /, /^Assignees: /, /^Milestone: /, /^Blocked by: /]) {
      expect(within(issueView()).queryByRole("button", { name })).toBeNull();
    }
    expect(within(itemEl("t2")).queryByTestId("card-status-control")).toBeNull();
    fireEvent.click(within(line).getByRole("button", { name: "Change token…" }));
    expect(r.host.onOpenProjectSettings).toHaveBeenCalledWith("project");
    fireEvent.click(screen.getByRole("button", { name: "Refresh" }));
    await waitFor(() => expect(within(issueView()).queryByTestId("properties-read-only")).toBeNull());
  });
});

describe("the controls of a card (DBR-FR-EGPC, DBR-FR-BIEZ)", () => {
  it("DBR-FR-EGPC: the status of a card opens its picker and no issue view, and a failure shows on the card with Retry", async () => {
    b.apply = () => Promise.reject({ code: "github_unreachable", message: "GitHub is unreachable." });
    await open(null);
    const control = within(itemEl("t1")).getByRole("button", { name: "Status: backlog. Change" });
    fireEvent.pointerDown(control, { pointerId: 1, buttons: 1 });
    fireEvent.pointerUp(control, { pointerId: 1 });
    fireEvent.click(control);
    await options();
    pick("ready");
    expect(queryIssueView()).toBeNull();
    expect(await within(itemEl("t1")).findByTestId("property-problem-status")).toHaveTextContent("GitHub is unreachable.");
    expect(within(itemEl("t1")).getByRole("button", { name: "Retry" })).toBeInTheDocument();
    expect(itemEl("t1")).toHaveAttribute("data-selected", "false");
  });

  it("DBR-FR-BIEZ: a card has Discuss and More actions, and neither opens the issue view", async () => {
    const { store } = await open(null);
    const card = within(itemEl("t1"));
    fireEvent.click(card.getByRole("button", { name: "Discuss T1" }));
    expect(store.snapshot().discussion.node).toMatchObject({ id: "t1" });
    fireEvent.click(card.getByRole("button", { name: "More actions" }));
    expect(screen.getAllByRole("menuitem").map((e) => e.textContent)).toEqual(["Copy link", "Remove from the plan…"]);
    fireEvent.click(screen.getByRole("menuitem", { name: "Remove from the plan…" }));
    expect(screen.getByTestId("delivery-remove-dialog")).toBeInTheDocument();
    expect(queryIssueView()).toBeNull();
  });
});
