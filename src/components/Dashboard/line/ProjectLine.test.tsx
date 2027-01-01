/**
 * The project line (`PRL-project-line.md`): its forms, its details, its menu,
 * the goal, and the dialog of the limit. The rules of the marks are in
 * `projectLineModel.test.ts`.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invokeMock(...args) }));
const listeners = vi.hoisted(() => ({}) as Record<string, ((event: { payload: unknown }) => void)[]>);
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, handler: (event: { payload: unknown }) => void) => {
    (listeners[name] ??= []).push(handler);
    return () => void (listeners[name] = (listeners[name] ?? []).filter((h) => h !== handler));
  }),
}));

import { useDashboardView } from "../../../state/dashboardView";
import { configureFactoryShell, type FactoryShellRoutes } from "../../../state/factoryTabs";
import { visibleToasts } from "../../../state/toasts";
import { dashboardBackend, refuse, type DashboardBackend } from "../../../test/dashboardFixtures";
import { coverageResult, factoryState, settings, spend } from "../../../test/factoryFixtures";
import { useDashboardData } from "../useDashboardData";
import { ProjectLine } from "./ProjectLine";

let backend: DashboardBackend;
const onReconcile = vi.fn();

beforeEach(() => {
  backend = dashboardBackend(invokeMock, listeners);
  onReconcile.mockClear();
});
afterEach(cleanup);

function Host({ full }: { full: boolean }) {
  const view = useDashboardView(undefined);
  return (
    <>
      <ProjectLine
        data={useDashboardData()}
        view={view}
        full={full}
        agent="Gerald"
        waiting={3}
        limitAsked={{ n: 0 }}
        onOpenMap={vi.fn()}
        onReconcile={onReconcile}
        onDrift={vi.fn()}
      />
      <output data-testid="shown">{JSON.stringify(view.side)}</output>
    </>
  );
}

async function show(full = true): Promise<HTMLElement> {
  render(<Host full={full} />);
  // The plan, the state, and the HLD index arrive on their own.
  await screen.findByRole("button", { name: /^Beta/ });
  await screen.findByRole("button", { name: /^Card capture/ });
  await screen.findByRole("button", { name: /^HLD, 2 files/ });
  return screen.getByTestId("project-line");
}
const press = (name: string | RegExp) => userEvent.click(screen.getByRole("button", { name }));
async function choose(name: string | RegExp, role: "menuitem" | "menuitemradio" = "menuitem") {
  await press("Project controls");
  await userEvent.click(screen.getByRole(role, { name }));
}

describe("the two forms", () => {
  it("HPN-FR-VMLU, PRL-FR-VMGU: a gap at the end of the line opens its document and the gaps of the HLD panel", async () => {
    const openHldPanel = vi.fn();
    configureFactoryShell({ openHldPanel } as unknown as FactoryShellRoutes);
    backend.answers.load_hld_gaps = { unplanned: ["FA-3"], changedSincePlanned: [] };
    await show();
    await userEvent.click(await screen.findByRole("button", { name: /^(FA-3|Alerts)/ }));
    expect(openHldPanel).toHaveBeenCalledTimes(1);
    expect(screen.getByTestId("shown")).toHaveTextContent('"path":"docs/HLD.md"');
  });

  it("PRL-FR-YOOZ, PRL-FR-HFVU, PRL-FR-XNNA: the names and the goal stand in the full form alone", async () => {
    const line = await show();
    expect(within(line).getByText("Card capture")).toBeInTheDocument();
    expect(within(line).getByRole("button", { name: "Set a goal" })).toBeInTheDocument();
    cleanup();
    const thin = await show(false);
    expect(thin).toHaveAttribute("data-full", "false");
    expect(within(thin).queryByRole("button", { name: "Set a goal" })).toBeNull();
  });

  it("PRL-FR-DYWH, PRL-FR-UTNW: the focus shows the details, the arrow keys move, and Escape closes them", async () => {
    const line = await show();
    const beta = within(line).getByRole("button", { name: /^Beta/ });
    beta.focus();
    expect(await screen.findByTestId("line-details")).toHaveTextContent("due 31 Mar 2027, release R1");
    await userEvent.keyboard("{ArrowRight}");
    expect(screen.getByTestId("line-details")).toHaveTextContent("Card capture");
    expect(screen.getByTestId("line-details")).toHaveTextContent("Tokenize");
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByTestId("line-details")).toBeNull();
    // One stop of the line is in the tab order.
    expect(line.querySelectorAll('[data-stop][tabindex="0"]')).toHaveLength(1);
  });

  it("PRL-FR-IZUO, PRL-FR-CFOE: a stop opens and closes its thing, and several HLD files give a choice", async () => {
    const line = await show();
    await userEvent.click(within(line).getByRole("button", { name: /^Card capture/ }));
    expect(screen.getByTestId("shown")).toHaveTextContent('{"kind":"feature","itemId":"f1"}');
    await userEvent.click(within(line).getByRole("button", { name: /^Card capture/ }));
    expect(screen.getByTestId("shown")).toHaveTextContent("null");
    await userEvent.click(within(line).getByRole("button", { name: /^HLD/ }));
    const files = screen.getByRole("menu", { name: "HLD" });
    await userEvent.click(within(files).getAllByRole("menuitem")[1]);
    expect(screen.getByTestId("shown")).toHaveTextContent('{"kind":"document","path":"server/HLD.md"}');
    expect(within(line).getByRole("button", { name: /^HLD/ })).toHaveAttribute("aria-current", "true");
    await userEvent.click(within(line).getByRole("button", { name: /^HLD/ }));
    await userEvent.click(within(screen.getByRole("menu", { name: "HLD" })).getAllByRole("menuitem")[1]);
    expect(screen.getByTestId("shown")).toHaveTextContent("null");
  });
});

describe("the folded line", () => {
  const sizes = { row: 800 };
  const resized: (() => void)[] = [];
  beforeEach(() => {
    sizes.row = 800;
    resized.length = 0;
    // jsdom has no layout: the whole line needs 2000 px in a row of `sizes.row`.
    vi.spyOn(Element.prototype, "clientWidth", "get").mockImplementation(() => sizes.row);
    vi.spyOn(Element.prototype, "scrollWidth", "get").mockReturnValue(2000);
    vi.stubGlobal(
      "ResizeObserver",
      class {
        constructor(done: () => void) {
          resized.push(done);
        }
        observe() {}
        disconnect() {}
      },
    );
  });
  afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });

  it("PRL-FR-GEQS: the folded line stops to name less as soon as it fits", async () => {
    // It needs 200 px for each named feature over the row.
    vi.spyOn(Element.prototype, "scrollWidth", "get").mockImplementation(function (this: Element) {
      return 500 + 200 * this.querySelectorAll('[data-feature="true"]').length;
    });
    sizes.row = 950;
    render(<Host full />);
    await screen.findByRole("button", { name: /^HLD, 2 files/ });
    await screen.findByRole("button", { name: /^Beta/ });
    await waitFor(() => expect(screen.getByRole("toolbar", { name: "Project" }).querySelectorAll('[data-feature="true"]')).toHaveLength(2));
  });

  it.each([
    { full: true, count: "1 part of the HLD with no plan" },
    { full: false, count: "2 finished milestones, 0 merged" },
  ])("PRL-FR-LNNO, PRL-FR-BKME: a line that does not fit folds, a count opens all features, and a wider row measures again (full: $full)", async ({ full, count }) => {
    backend.answers.load_hld_gaps = { unplanned: ["FA-3"], changedSincePlanned: [] };
    backend.answers.load_delivery_milestones = {
      source: { kind: "file", flowId: "plan.flow.md", path: "plan.flow.md" },
      planName: "Plan",
      milestones: [
        { itemId: "d1", name: "Alpha", due: null, release: null, current: false },
        { itemId: "d2", name: "Preview", due: null, release: null, current: false },
        { itemId: "m1", name: "Beta", due: "2027-03-31", release: "R1", current: true },
      ],
      readAt: null,
      stale: false,
    };
    render(<Host full={full} />);
    // Every loader answered: the plan, the state, the milestones, and the gaps of the HLD.
    await screen.findByRole("button", { name: /^HLD, 2 files, 1 / });
    await screen.findByRole("button", { name: /^Beta/ });
    await screen.findByRole("button", { name: count });
    // PRL-FR-HIZV: the bar of the current milestone has a part for each state.
    const bar = screen.getByRole("button", { name: /^Beta/ }).querySelectorAll(".dash-meter i");
    expect([...bar].map((part) => part.getAttribute("data-kind"))).toContain("you");
    expect(screen.getByRole("toolbar", { name: "Project" })).toHaveAttribute("data-folded", "true");
    await press(count);
    expect(screen.getByTestId("shown")).toHaveTextContent('{"kind":"features"}');
    await press(count);
    expect(screen.getByTestId("shown")).toHaveTextContent("null");

    sizes.row = 2400;
    act(() => resized.forEach((done) => done()));
    expect(screen.getByRole("toolbar", { name: "Project" })).toHaveAttribute("data-folded", "false");
    expect(screen.queryByRole("button", { name: count })).toBeNull();
  });
});

describe("the menu", () => {
  it("PRL-FR-OGVE, PRL-FR-UJCR: it marks the level, and a choice sets it for the project", async () => {
    backend.answers.set_factory_autonomy = factoryState({ autonomy: { project: "batch", items: [] } });
    await show();
    await press("Project controls");
    const levels = within(screen.getByRole("group", { name: "How work starts" })).getAllByRole("menuitemradio");
    expect(levels.map((l) => [l.textContent, l.getAttribute("aria-checked")])).toEqual([
      ["Step by step", "true"],
      ["Batch", "false"],
      ["Run to next gate", "false"],
    ]);
    await userEvent.click(levels[1]);
    expect(backend.calls("set_factory_autonomy")).toEqual([{ scope: { kind: "project" }, level: "batch" }]);
    await press("Project controls");
    await waitFor(() => expect(screen.getByRole("menuitemradio", { name: "Batch" })).toBeChecked());
  });

  it("PRL-FR-QOFK: a refused level keeps the mark, and the refusal is a toast", async () => {
    backend.answers.set_factory_autonomy = refuse("io_failed", "The disk is full.");
    await show();
    await choose("Batch", "menuitemradio");
    await waitFor(() => expect(visibleToasts()).toHaveLength(1));
    await press("Project controls");
    expect(screen.getByRole("menuitemradio", { name: "Step by step" })).toBeChecked();
  });

  it("PRL-FR-SYJN: new runs pause and resume, and the line says who paused them", async () => {
    backend.answers.pause_factory = factoryState({ paused: { reason: "author", at: "2026-12-26T12:00:00Z" } });
    backend.answers.resume_factory = factoryState();
    await show(false);
    await choose("Pause new runs");
    expect(backend.calls("pause_factory")).toEqual([{ reason: "author" }]);
    expect(await screen.findByTestId("paused-note")).toHaveTextContent("New runs are paused by you");
    await press("Resume");
    await waitFor(() => expect(screen.queryByTestId("paused-note")).toBeNull());
  });

  it("PRL-FR-TVLZ, PRL-FR-YHJH: a component filters the line and is named on it", async () => {
    backend.answers.get_factory_settings = settings({ components: [{ name: "server" }] as never });
    await show();
    await choose("server", "menuitemradio");
    expect(await screen.findByTitle("Only server is shown")).toBeInTheDocument();
    expect(screen.queryByText("Card capture")).toBeNull();
    expect(screen.getByText("Refunds")).toBeInTheDocument();
  });

  it("PRL-FR-OGVE, RCT-FR-TOFZ: what waits opens in the side, and Reconcile opens its tab", async () => {
    await show();
    await choose("Waits for you (3)");
    expect(screen.getByTestId("shown")).toHaveTextContent('{"kind":"waits"}');
    await choose("Reconcile");
    expect(onReconcile).toHaveBeenCalledOnce();
  });
});

describe("the goal", () => {
  it("PRL-FR-HKVW: the author writes it in place, a refusal keeps the text, and an empty text removes it", async () => {
    backend.answers.set_factory_focus = refuse("io_failed", "The disk is full.");
    await show();
    await press("Set a goal");
    await userEvent.type(screen.getByRole("textbox", { name: "Goal" }), "Take card payments");
    await userEvent.selectOptions(screen.getByRole("combobox", { name: "Add an item to the goal" }), "f1");
    await press("Save");
    expect(await screen.findByRole("alert")).toHaveTextContent("The disk is full.");
    const saved = { text: "Take card payments", items: [{ itemId: "f1" }] };
    backend.answers.set_factory_focus = ({ focus }: { focus: unknown }) => ({ since: "x", changed: [], maintainer: [], outside: [], focusProposal: null, focus: focus ? saved : null });
    await press("Save");
    expect(backend.calls("set_factory_focus").pop()).toEqual({ focus: { text: "Take card payments", itemIds: ["f1"] } });
    const goal = await screen.findByRole("button", { name: "Goal: Take card payments. Edit" });
    await waitFor(() => expect(goal).toHaveFocus());
    await userEvent.click(goal);
    await userEvent.clear(screen.getByRole("textbox", { name: "Goal" }));
    await press("Save");
    expect(await screen.findByRole("button", { name: "Set a goal" })).toBeInTheDocument();
    expect(backend.calls("set_factory_focus").pop()).toEqual({ focus: null });
  });
});

describe("the limit", () => {
  const reached = () =>
    (backend.answers.load_factory_spend = ({ scope }: { scope: { kind: string } }) =>
      spend({ scope: scope as never, limit: scope.kind === "milestone" ? { money: 40, tokens: null } : null, reached: scope.kind === "milestone" }));

  it("PRL-FR-WTPW, PRL-FR-DZQO, PRL-FR-QKQU, PRL-FR-DEIV: the reached limit opens the dialog, which saves the new one", async () => {
    reached();
    backend.answers.set_factory_limit = spend();
    await show();
    await userEvent.click(await screen.findByRole("button", { name: "Spend and limit" }));
    const dialog = screen.getByRole("dialog", { name: "Spend and limit" });
    await waitFor(() => expect(within(dialog).getByTestId("factory-spend")).toHaveTextContent(/Beta.*5 runs, 1 report tokens alone.*Project.*5 runs/));
    const money = within(dialog).getByRole("textbox", { name: "Money (USD)" });
    expect(money).toHaveValue("40");
    await userEvent.clear(money);
    await userEvent.type(money, "120");
    await userEvent.click(within(dialog).getByRole("button", { name: "Save" }));
    expect(backend.calls("set_factory_limit")).toEqual([{ scope: { kind: "milestone", itemId: "m1" }, limit: { money: 120, tokens: null } }]);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("PRL-FR-DEIV, PRL-FR-ASPK: the release has its own limit, and a refused Clear keeps the dialog with the reason", async () => {
    reached();
    backend.answers.set_factory_limit = refuse("io_failed", "The disk is full.");
    await show();
    await choose("Spend and limit…");
    const dialog = screen.getByRole("dialog", { name: "Spend and limit" });
    await userEvent.click(within(dialog).getByRole("radio", { name: "Release R1" }));
    await waitFor(() => expect(within(dialog).getByTestId("factory-limit-stored")).toHaveTextContent("No limit is set."));
    await userEvent.click(within(dialog).getByRole("button", { name: "Clear limit" }));
    expect(await within(dialog).findByTestId("factory-limit-error")).toHaveTextContent("The disk is full.");
    expect(backend.calls("set_factory_limit")).toEqual([{ scope: { kind: "release", name: "R1" }, limit: null }]);
  });
});

it("PRL-FR-WZTB, PRL-FR-VIAO, TCC-FR-PNFF: the details state the time of an old read, and that the task coverage is old", async () => {
  backend.answers.load_delivery_milestones = {
    source: { kind: "file", flowId: "plan.flow.md", path: "plan.flow.md" },
    planName: "Plan",
    milestones: [{ itemId: "m1", name: "Beta", due: null, release: "R1", current: true }],
    readAt: "2026-12-26T09:00:00Z",
    stale: true,
  };
  backend.answers.load_task_coverage = [coverageResult({ old: true })];
  const line = await show();
  within(line).getByRole("button", { name: /^Beta/ }).focus();
  expect(await screen.findByTestId("line-details")).toHaveTextContent("The plan was read");
  await userEvent.keyboard("{ArrowRight}");
  expect(screen.getByTestId("line-details")).toHaveTextContent("Task coverage is old");
});

it("PRL-FR-UVZK, DSH-FR-18: the line keeps what it shows when a later read fails, and Try again reads again", async () => {
  await show();
  backend.answers.get_factory_state = refuse("io_failed", "The disk is full.");
  backend.emit("factory-changed");
  expect(await screen.findByRole("alert")).toHaveTextContent("The state of the project could not be read.");
  expect(screen.getByText("Card capture")).toBeInTheDocument();
  delete backend.answers.get_factory_state;
  await press("Try again");
  await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
});
