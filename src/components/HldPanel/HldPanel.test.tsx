/**
 * The HLD panel (`HPN-hld-panel.md`): the outline of each document, the Gaps
 * view with the choices of the author, the filter, and the states of the list.
 * The rules of the rows, the names, and the filters are in the model tests.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invokeMock(...args) }));
const listeners: Record<string, ((event: never) => void)[]> = {};
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, handler: (event: never) => void) => {
    (listeners[name] ??= []).push(handler);
    return () => {
      listeners[name] = (listeners[name] ?? []).filter((h) => h !== handler);
    };
  }),
}));
vi.mock("./HldConversionDialog", () => ({
  HldConversionDialog: ({ onClose }: { onClose: () => void }) => <button onClick={onClose}>conversion dialog</button>,
}));

const planHld = vi.fn(async (_input: { path: string; part: string | null }) => true);
vi.mock("../Editor/hld/planHld", () => ({ planHld: (input: { path: string; part: string | null }) => planHld(input) }));

import { resetLogBufferForTest } from "../../logging";
import { publishProjectAgents, resetAgentRegistry } from "../../state/agentRegistry";
import { EditSessionStore } from "../../state/editSessions";
import { configureFactoryShell, openHldGaps, resetFactoryTabsForTest, takeHldRequest, type FactoryShellRoutes } from "../../state/factoryTabs";
import { resetHldIndexForTest } from "../../state/hldIndex";
import { resetHldPanel } from "../../state/hldPanel";
import { factoryState, gaps, hldIndex, PLAN_DOC } from "../../test/factoryFixtures";
import type { HldGaps, HldIndex, HldPart, ProjectAgent } from "../../types";
import { publishHldEditor, resetActiveHldEditorForTest, type ActiveHldEditor } from "../Editor/hld/activeHldEditor";
import type { OutlineEntry } from "../Editor/outline";
import { HldPanel } from "./index";

const heading = (title: string, level: number): HldPart => ({
  key: title, kind: "section", requirementId: null, title, section: null, line: 1, level, textHash: "h", tickets: [],
});
const entry = (level: OutlineEntry["level"], text: string, offset: number): OutlineEntry => ({
  level, text, target: { kind: "source", offset },
});

let index: HldIndex;
let gapData: HldGaps;
let factory: ReturnType<typeof factoryState>;
let readIndex: () => Promise<unknown>;
let routes: { openFile: ReturnType<typeof vi.fn>; openHldPanel: ReturnType<typeof vi.fn> };
const onAddHldFile = vi.fn();

/** Two documents: the fixture with a title and sections, and the one of the server. */
const twoDocuments = (): HldIndex => {
  const two = hldIndex();
  two.files[0].parts = [heading("Product", 1), heading("Capabilities", 2), heading("Checkout", 3), ...two.files[0].parts];
  two.files[1].parts = [heading("Server design", 1), heading("Checkout API", 2), ...two.files[1].parts];
  return two;
};

beforeEach(() => {
  resetLogBufferForTest();
  resetFactoryTabsForTest();
  resetHldIndexForTest();
  resetHldPanel();
  resetActiveHldEditorForTest();
  resetAgentRegistry();
  for (const k in listeners) delete listeners[k];
  index = twoDocuments();
  gapData = gaps();
  factory = factoryState({ roles: { planning: "a3", floor: null, reconcile: null, architecture: null } });
  readIndex = () => Promise.resolve(index);
  onAddHldFile.mockReset();
  planHld.mockClear();
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) => {
    switch (cmd) {
      case "append_log_records":
      case "decide_hld_part":
        return Promise.resolve();
      case "load_hld_index":
        return readIndex();
      case "load_hld_gaps":
        return Promise.resolve(gapData);
      case "get_factory_state":
      case "set_factory_shelf":
        return Promise.resolve(factory);
      case "get_delivery_source":
        return Promise.resolve({ kind: "file", flowId: "plan.flow.md", path: "plan.flow.md" });
      case "load_artifact_contents_by_id":
        return Promise.resolve({ body: JSON.stringify(PLAN_DOC), checksum: "c" });
      default:
        return Promise.reject(new Error(`unexpected ${cmd}`));
    }
  });
  routes = { openFile: vi.fn(), openHldPanel: vi.fn() };
  configureFactoryShell(routes as unknown as FactoryShellRoutes);
  publishProjectAgents([{ agent: { id: "a3", nickname: "Gerald" }, scope: "project", availability: "ready" } as unknown as ProjectAgent]);
});
afterEach(cleanup);

const show = () => render(<HldPanel sessions={new EditSessionStore()} onAddHldFile={onAddHldFile} />);
/** The panel with the index read. A test that needs the gaps or the Factory state waits for what they show. */
async function shown() {
  const view = show();
  await screen.findByRole("radio", { name: /^Gaps/ });
  return view;
}
const button = (name: string) => screen.getByRole("button", { name });
const press = (name: string) => userEvent.click(button(name));
const decisions = () => invokeMock.mock.calls.filter((c) => c[0] === "decide_hld_part").map((c) => c[1]);
const rows = (name: string) =>
  within(screen.getByRole("list", { name })).getAllByRole("button").filter((b) => b.dataset.level).map((b) => b.textContent);
const openGaps = () => userEvent.click(screen.getByRole("radio", { name: /^Gaps/ }));

/** The HLD document of the active Editor tab. */
function activeEditor(over: Partial<ActiveHldEditor> = {}): ActiveHldEditor {
  const entries = [entry(1, "Product", 0), entry(2, "Capabilities", 10), entry(3, "Checkout now", 30)];
  return {
    path: "docs/HLD.md",
    headings: { subscribe: () => () => {}, getSnapshot: () => entries, reveal: vi.fn() },
    ranges: () => [
      { key: "Product", start: 0, end: 90 },
      { key: "FA-1", start: 20, end: 29 },
      { key: "Checkout", start: 30, end: 90 },
    ],
    selected: null,
    select: vi.fn(),
    reveal: vi.fn(),
    ...over,
  };
}

describe("the outline", () => {
  it("HPN-FR-AUAR, HPN-FR-TXLM: the filter, the selector, and the list follow the header with no footer, and Tab reaches each control in that order", async () => {
    await shown();
    const panel = screen.getByTestId("hld-panel");
    expect([...panel.children].map((el) => el.className)).toEqual(["panel-header", "panel-controls", "vpanel__body"]);
    const reached: (string | null)[] = [];
    for (let i = 0; i < 5; i += 1) {
      await userEvent.tab();
      reached.push(document.activeElement!.getAttribute("aria-label") ?? document.activeElement!.textContent);
    }
    expect(reached).toEqual(["Filter headings", "Outline", "Headings of Product", "Product", "Actions of Product"]);
  });

  it("HPN-FR-UTAO, HPN-FR-XROK, HPN-FR-MKCV: a document row shows the title, expands its headings, and each one opens its document there", async () => {
    await shown();
    const product = button("Product");
    expect(product).toHaveAttribute("title", "docs/HLD.md");
    expect(screen.queryByText("HLD.md")).toBeNull();
    const caret = button("Headings of Server design");
    expect(caret).toHaveAttribute("aria-expanded", "false");
    await userEvent.click(caret);
    expect(caret).toHaveAttribute("aria-expanded", "true");
    expect(rows("Headings of Server design")).toEqual(["Checkout API"]);
    await press("Checkout API");
    expect(routes.openFile).toHaveBeenCalledWith("server/HLD.md");
    expect(takeHldRequest("server/HLD.md")).toEqual({ featureId: "Checkout API" });
    await userEvent.click(caret);
    expect(screen.queryByRole("list", { name: "Headings of Server design" })).toBeNull();
    await userEvent.click(product);
    expect(takeHldRequest("docs/HLD.md")).toEqual({ featureId: "Product" });
  });

  it("HPN-FR-DTEC, HPN-FR-WXMB, HPN-FR-ZHWE, HPN-FR-MKCV: the document of the active tab expands with the headings of its buffer, and a heading moves the caret there", async () => {
    const view = await shown();
    let entries = [entry(1, "Product", 0), entry(2, "Capabilities", 10), entry(3, "Checkout", 30)];
    let edited = () => {};
    const headings = { subscribe: (l: () => void) => ((edited = l), () => {}), getSnapshot: () => entries, reveal: vi.fn() };
    const editor = activeEditor({ selected: "FA-1", headings });
    act(() => void publishHldEditor(editor));
    expect(rows("Headings of Product")).toEqual(["Capabilities", "Checkout"]);
    entries = [...entries.slice(0, 2), entry(3, "Checkout now", 30)];
    act(() => edited());
    expect(rows("Headings of Product")).toEqual(["Capabilities", "Checkout now"]);
    // The selected part stands below Capabilities, so that heading has the mark.
    expect(button("Capabilities")).toHaveAttribute("aria-current", "true");
    await press("Checkout now");
    expect(editor.headings.reveal).toHaveBeenCalledWith(expect.objectContaining({ text: "Checkout now" }));
    expect(editor.select).toHaveBeenCalledWith("Checkout");
    expect(routes.openFile).not.toHaveBeenCalled();
    // The author collapses it, and a move of the caret does not expand it again.
    await press("Headings of Product");
    act(() => void publishHldEditor({ ...editor, selected: "Checkout" }));
    expect(screen.queryByRole("list", { name: "Headings of Product" })).toBeNull();
    // Nor does a return to the panel.
    view.unmount();
    await shown();
    expect(screen.queryByRole("list", { name: "Headings of Product" })).toBeNull();
  });

  it("HPN-FR-TFYM: one document shows its headings with no document row, and its file name where it has no title", async () => {
    index.files = [index.files[0]];
    const view = await shown();
    expect(rows("Headings of Product")).toEqual(["Product", "Capabilities", "Checkout"]);
    expect(screen.queryByRole("button", { name: /^Headings of/ })).toBeNull();
    view.unmount();
    resetHldIndexForTest();
    index.files[0].parts = [];
    await shown();
    expect(screen.getByRole("list", { name: "Headings of HLD.md" })).toHaveTextContent("HLD.mdNo headings");
    await press("HLD.md");
    expect(routes.openFile).toHaveBeenCalledWith("docs/HLD.md");
  });

  it("HPN-FR-SWGZ, HPN-FR-XROK: a file that is missing opens nothing, and equal names show their paths", async () => {
    index.files[0].parts = [];
    index.files[1].parts = [];
    index.files.push({ path: "gone/plan.md", component: null, missing: true, parts: [] });
    await shown();
    const list = screen.getByRole("list", { name: "HLD documents" });
    expect(within(list).getByText("plan.md").closest("li")).toHaveTextContent("plan.mdnot found");
    expect(within(list).queryByRole("button", { name: /plan\.md/ })).toBeNull();
    expect(button("HLD.md docs/HLD.md")).toBeInTheDocument();
    expect(button("HLD.md server/HLD.md")).toBeInTheDocument();
  });

  it("HPN-FR-VWFZ, HLE-FR-TVLF: the row menu takes the choices of the author, also under an earlier name of the part", async () => {
    index.files = [index.files[0]];
    const view = await shown();
    const labels = () => screen.getAllByRole("menuitem").map((i) => i.textContent);
    await press("Actions of Checkout");
    await waitFor(() => expect(labels()).toEqual(["Plan this with @Gerald", "No ticket needed", "Put on the shelf…"]));
    await userEvent.click(screen.getByRole("menuitem", { name: "Plan this with @Gerald" }));
    expect(planHld).toHaveBeenCalledWith(expect.objectContaining({ path: "docs/HLD.md", part: "Checkout" }));
    await press("Actions of Checkout");
    await userEvent.click(screen.getByRole("menuitem", { name: "No ticket needed" }));
    expect(decisions()).toEqual([{ part: "Checkout", decision: "no_ticket" }]);
    view.unmount();
    // HLI-FR-DNWK: the decision and the shelf entry name the section too.
    index.files[0].parts[2].section = "Capabilities";
    const earlier = "Capabilities > Checkout";
    gapData = { ...gaps(), decisions: [{ part: earlier, decision: "no_ticket" }] };
    factory = { ...factory, shelf: [{ target: { kind: "hld_feature", featureId: earlier }, note: null, until: null }] } as typeof factory;
    await shown();
    await press("Actions of Checkout");
    await waitFor(() => expect(labels()).toEqual(["Plan this with @Gerald", "Remove decision", "Take off the shelf"]));
  });
});

describe("the Gaps view", () => {
  it("HPN-FR-ESMW, HPN-FR-DHZX, HPN-FR-HCWD, HPN-FR-ZNFJ, HPN-FR-YERB: the selector has the count, a row names its document, opens its part, and offers its choices", async () => {
    gapData = { ...gaps(), missingDecisions: ["Gone"] };
    await shown();
    expect(screen.getByRole("radio", { name: "Outline" })).toBeChecked();
    expect(await screen.findByRole("radio", { name: "Gaps: 3" })).toHaveTextContent("Gaps 3");
    await openGaps();
    const none = within(screen.getByRole("region", { name: "No ticket" }));
    expect(none.getByRole("button", { name: /^FA-3 Alerts/ })).toHaveTextContent("FA-3 AlertsProduct");
    await userEvent.click(none.getByRole("button", { name: /^FA-3 Alerts/ }));
    expect(takeHldRequest("docs/HLD.md")).toEqual({ featureId: "FA-3" });
    await userEvent.click(none.getByRole("button", { name: "No ticket needed" }));
    await userEvent.click(within(screen.getByRole("region", { name: "Not in the HLD" })).getByRole("button", { name: "Remove decision" }));
    expect(decisions()).toEqual([
      { part: "FA-3", decision: "no_ticket" },
      { part: "Gone", decision: null },
    ]);
    await userEvent.click(none.getByRole("button", { name: "Put on the shelf…" }));
    expect(screen.getByRole("dialog", { name: "Put FA-3 on the shelf" })).toHaveTextContent("Work that is in the plan already goes on.");
  });

  it("HPN-FR-HCWD: a row of the document in the active tab goes to its part there", async () => {
    await shown();
    const editor = activeEditor();
    act(() => void publishHldEditor(editor));
    await openGaps();
    await userEvent.click(await screen.findByRole("button", { name: /^FA-3 Alerts/ }));
    expect(editor.reveal).toHaveBeenCalledWith("FA-3");
    expect(routes.openFile).not.toHaveBeenCalled();
  });

  it("HPN-FR-HUVN, HPN-FR-QMTB, HPN-FR-YERB: the event reads the gaps again, a list with only decisions says so, and a decision can go back", async () => {
    index.files = [index.files[0]];
    index.files[0].parts.push({ ...heading("Export", 1), level: null, kind: "feature" });
    const reported: HldGaps = {
      ...gaps(), unplanned: ["Export"], changedSincePlanned: [], checkedAt: "2026-12-20T09:00:00Z",
      findings: [{ kind: "no_ticket", part: "Export", text: "No ticket delivers it." }],
    };
    gapData = reported;
    await shown();
    await openGaps();
    expect(await screen.findByRole("radio", { name: "Gaps: 1" })).toBeChecked();
    // HPN-FR-DHZX: one document needs no name on its rows.
    expect(screen.getByRole("button", { name: /^Export/ })).toHaveTextContent("ExportNo ticket: No ticket delivers it.");
    gapData = { ...reported, unplanned: [], findings: [], decisions: [{ part: "Export", decision: "no_ticket" }] };
    act(() => (listeners["hld-index-changed"] ?? []).forEach((h) => h({ payload: {} } as never)));
    const decided = within(await screen.findByRole("region", { name: "Decided" }));
    expect(screen.getByText("No gaps")).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "Gaps" })).toBeChecked();
    await userEvent.click(decided.getByRole("button", { name: "Remove decision" }));
    expect(decisions()).toEqual([{ part: "Export", decision: null }]);
  });

  it.each([
    ["after a check", "2026-12-20T09:00:00Z", "No gaps"],
    ["before a check", null, "No check ran yet. Ask Gerald what is missing in the HLD."],
  ])("HPN-FR-QMTB: with no row %s the view says so", async (_case, checkedAt, sentence) => {
    gapData = { ...gaps(), unplanned: [], changedSincePlanned: [], checkedAt };
    await shown();
    await openGaps();
    expect(await screen.findByText(sentence)).toBeInTheDocument();
  });
});

describe("the filter", () => {
  it("HPN-FR-PYVQ, HPN-FR-FCID, HPN-FR-NZZD, HPN-FR-QWJE: it searches each document, then the gaps, and stays while the panel is away", async () => {
    const view = await shown();
    await userEvent.type(screen.getByRole("textbox", { name: "Filter headings" }), "checkout");
    expect(rows("Headings of Product")).toEqual(["Capabilities", "Checkout"]);
    expect(button("Capabilities")).toHaveClass("hld-panel__main--muted");
    expect(rows("Headings of Server design")).toEqual(["Checkout API"]);
    await userEvent.type(screen.getByRole("textbox", { name: "Filter headings" }), " api");
    expect(screen.queryByRole("button", { name: "Product" })).toBeNull();
    await userEvent.clear(screen.getByRole("textbox", { name: "Filter headings" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Filter headings" }), "server des");
    expect(button("Server design")).toBeInTheDocument();
    expect(screen.queryByRole("list", { name: "Headings of Server design" })).toBeNull();
    await userEvent.clear(screen.getByRole("textbox", { name: "Filter headings" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Filter headings" }), "zzz");
    expect(screen.getByText("No heading matches this filter.")).toBeInTheDocument();
    await openGaps();
    expect(await screen.findByText("No gap matches this filter.")).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "Gaps: 2" })).toBeChecked();
    view.unmount();
    await shown();
    expect(screen.getByRole("textbox", { name: "Filter gaps" })).toHaveValue("zzz");
  });

  it("HPN-FR-VMLU: a gap outside the panel shows the Gaps view with an empty filter", async () => {
    await shown();
    await userEvent.type(screen.getByRole("textbox", { name: "Filter headings" }), "zzz");
    act(() => openHldGaps());
    expect(routes.openHldPanel).toHaveBeenCalledTimes(1);
    expect(screen.getByRole("textbox", { name: "Filter gaps" })).toHaveValue("");
    expect(await screen.findByRole("region", { name: "No ticket" })).toBeInTheDocument();
  });
});

describe("the states", () => {
  it("HPN-FR-JMIO: a project with no HLD file offers the setting, with no filter", async () => {
    index = { files: [], duplicates: [], legacyIds: false };
    show();
    expect(await screen.findByText("No HLD yet.")).toBeInTheDocument();
    expect(screen.queryByRole("textbox")).toBeNull();
    await press("Add HLD file…");
    expect(onAddHldFile).toHaveBeenCalledTimes(1);
  });

  it("HPN-FR-ETRZ: the first read shows that it runs, a failure can run again, and a later failure keeps the list", async () => {
    readIndex = () => Promise.reject({ code: "io", message: "no" });
    show();
    expect(screen.getByText("Reading the HLD…")).toBeInTheDocument();
    expect(await screen.findByText("The HLD could not be read.")).toBeInTheDocument();
    readIndex = () => Promise.resolve(index);
    await press("Try again");
    expect(await screen.findByRole("button", { name: "Product" })).toBeInTheDocument();
    let failed = false;
    readIndex = () => {
      failed = true;
      return Promise.reject({ code: "io", message: "no" });
    };
    act(() => (listeners["hld-index-changed"] ?? []).forEach((h) => h({ payload: {} } as never)));
    await waitFor(() => expect(failed).toBe(true));
    await act(async () => {});
    expect(button("Product")).toBeInTheDocument();
  });

  it("HPN-FR-LGHI, HCD-FR-KTRA: the header menu converts the IDs while there are some, and the dialog stays after the menu goes", async () => {
    index.legacyIds = true;
    await shown();
    await press("HLD panel actions");
    await userEvent.click(screen.getByRole("menuitem", { name: "Convert HLD IDs…" }));
    index = { ...index, legacyIds: false };
    act(() => (listeners["hld-index-changed"] ?? []).forEach((h) => h({ payload: {} } as never)));
    await waitFor(() => expect(screen.queryByRole("button", { name: "HLD panel actions" })).toBeNull());
    await press("conversion dialog");
    expect(screen.queryByRole("button", { name: "conversion dialog" })).toBeNull();
  });
});
