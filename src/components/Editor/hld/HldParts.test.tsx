/**
 * The HLD parts of the Editor tab of an HLD file (`HLE-hld-editor.md`): the
 * outline, the HLD tree, the Gaps view, the trace band, the subject of the next
 * message, the addressee, the outline toggle, and the `HLD` chip of the tab
 * strip.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invokeMock(...args) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));
vi.mock("./HldConversionDialog", () => ({
  HldConversionDialog: ({ onClose }: { onClose: () => void }) => <button onClick={onClose}>conversion dialog</button>,
}));

import { TabStrip } from "../../TabStrip";
import { DASHBOARD_TAB } from "../../../hooks/shell/tabRecords";
import { resetLogBufferForTest } from "../../../logging";
import { configureFactoryShell, resetFactoryTabsForTest, type FactoryShellRoutes } from "../../../state/factoryTabs";
import { resetHldIndexForTest } from "../../../state/hldIndex";
import { factoryState, gaps, hldIndex, plan } from "../../../test/factoryFixtures";
import type { HldTrace } from "../../../types";
import type { OutlineEntry } from "../outline";
import { ActionCluster } from "../toolbar";
import { addressed, HldDocumentLayout, useHldSubject } from "./HldLayout";
import type { HldEditor } from "./useHldEditor";

const trace: HldTrace = {
  feature: { id: "FA-1", title: "Capture", path: "docs/HLD.md", line: 3, textHash: "h1" },
  items: [{ itemId: "f1", kind: "feature", name: "Card capture", status: "waiting" }],
  tasks: [{ itemId: "t1", taskText: { kind: "task", taskId: "d-t1" } }],
  runs: [],
  commits: [],
};

const load = <T,>(data: T | null, error: string | null = null) => ({ data, error, refresh: vi.fn() });

const heading = (level: OutlineEntry["level"], text: string, offset: number): OutlineEntry => ({
  level,
  text,
  target: { kind: "source", offset },
});
/** The headings of the open file, and where its parts stand. */
const HEADINGS = [heading(1, "Product", 0), heading(2, "FA-1 Capture", 10), heading(3, "", 20)];
const RANGES = [
  { key: "Product", start: 0, end: 40 },
  { key: "FA-1", start: 10, end: 20 },
];

/** The gap analysis with a link of each kind of part. */
const linkedGaps = () => ({
  ...gaps(),
  linked: [
    { featureId: "FA-1", itemIds: ["f1", "t1"] },
    { featureId: "Product", itemIds: ["f1"] },
  ],
});

function hldEditor(over: Partial<HldEditor> = {}): HldEditor {
  const index = hldIndex();
  index.files[0].parts.unshift({
    key: "Product",
    kind: "section",
    requirementId: null,
    title: "Product",
    section: null,
    line: 1,
    level: 1,
    textHash: "h0",
    tickets: [],
  });
  index.files[0].parts[1].section = "Product";
  return {
    path: "docs/HLD.md",
    file: index.files[0],
    index,
    gaps: load(linkedGaps()),
    state: load(factoryState({ items: [...factoryState().items.slice(0, 8)] })),
    plan: load(plan()),
    trace: load(trace),
    headings: { subscribe: () => () => {}, getSnapshot: () => HEADINGS, reveal: vi.fn() },
    ranges: () => RANGES,
    selected: null,
    select: vi.fn(),
    activate: vi.fn(),
    view: "outline",
    setView: vi.fn(),
    outlineHidden: false,
    toggleOutline: vi.fn(),
    planner: "planner",
    architect: "architect",
    decompose: vi.fn(),
    planPart: vi.fn(),
    selectionPlan: vi.fn(() => null),
    analyzeGaps: vi.fn(),
    chipNote: () => null,
    ...over,
  };
}

let routes: { [K in keyof FactoryShellRoutes]: ReturnType<typeof vi.fn> };

beforeEach(() => {
  resetLogBufferForTest();
  resetFactoryTabsForTest();
  resetHldIndexForTest();
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) => {
    if (cmd === "append_log_records") return Promise.resolve();
    if (cmd === "load_hld_index") return Promise.resolve(hldIndex());
    if (cmd === "decide_hld_part") return Promise.resolve();
    return Promise.reject(new Error(`unexpected ${cmd}`));
  });
  routes = {
    openTab: vi.fn(),
    relabel: vi.fn(),
    close: vi.fn(),
    openFile: vi.fn(),
    openRun: vi.fn(),
    openRuns: vi.fn(),
    showPlanItem: vi.fn(),
  };
  configureFactoryShell(routes as unknown as FactoryShellRoutes);
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

const outline = () => screen.getByTestId("hld-outline");

const headingsOf = (file: string) => within(screen.getByRole("list", { name: `Headings of ${file}` }));
const decisions = () => invokeMock.mock.calls.filter((c) => c[0] === "decide_hld_part").map((c) => c[1]);
const menuLabels = () => screen.getAllByRole("menuitem").map((i) => i.textContent);

describe("HLD outline", () => {
  it("HLE-FR-WXMB: the outline lists the headings of the file by level, and no heading with no text", () => {
    const hld = hldEditor();
    hld.index.files = [hld.index.files[0]];
    render(<HldDocumentLayout hld={{ ...hld, selected: "FA-1" }}>doc</HldDocumentLayout>);
    const rows = headingsOf("HLD.md").getAllByRole("button").filter((b) => b.dataset.level);
    expect(rows.map((b) => [b.textContent, b.dataset.level, b.getAttribute("aria-current")])).toEqual([
      ["Product", "1", null],
      ["FA-1 Capture", "2", "true"],
    ]);
    expect(within(rows[1]).getByText("FA-1")).toHaveClass("hld-outline__id");
  });

  it("HLE-FR-PNUW: activating a heading goes to it and selects its part", async () => {
    const hld = hldEditor();
    render(<HldDocumentLayout hld={hld}>doc</HldDocumentLayout>);
    await userEvent.click(headingsOf("HLD.md").getByRole("button", { name: "FA-1 Capture" }));
    expect(hld.headings.reveal).toHaveBeenCalledWith(HEADINGS[1]);
    expect(hld.select).toHaveBeenCalledWith("FA-1");
  });

  it("HLE-FR-UTAO, HLE-FR-MKCV: several files make a tree; a heading of another file opens it there", async () => {
    const hld = hldEditor();
    hld.index.files[1].parts[0].level = 2;
    render(<HldDocumentLayout hld={hld}>doc</HldDocumentLayout>);
    const nodes = within(outline()).getAllByRole("button", { name: /HLD\.md/ });
    expect(nodes.map((n) => n.textContent)).toEqual(["▾HLD.mddesktop", "▸HLD.mdserver"]);
    await userEvent.click(nodes[1]);
    await userEvent.click(within(outline()).getByRole("button", { name: "SV-1 Refund API" }));
    expect(hld.activate).toHaveBeenCalledWith("server/HLD.md", "SV-1");
  });

  it("HLE-FR-TVLF, HLE-FR-VWFZ: the row menu plans the part and takes the choices of the author", async () => {
    const hld = hldEditor();
    const { rerender } = render(<HldDocumentLayout hld={hld}>doc</HldDocumentLayout>);
    const open = () => userEvent.click(screen.getByRole("button", { name: "Actions of FA-1 Capture" }));
    await open();
    expect(menuLabels()).toEqual(["Plan this with @planner", "No ticket needed", "Put on the shelf…"]);
    await userEvent.click(screen.getByRole("menuitem", { name: "Plan this with @planner" }));
    expect(hld.planPart).toHaveBeenCalledWith("docs/HLD.md", "FA-1", undefined);
    await open();
    await userEvent.click(screen.getByRole("menuitem", { name: "No ticket needed" }));
    expect(decisions()).toEqual([{ part: "FA-1", decision: "no_ticket" }]);
    // HLI-FR-DNWK: a choice under an earlier name of the part counts too.
    const earlier = "Product > Capture";
    const decided = { ...linkedGaps(), decisions: [{ part: earlier, decision: "no_ticket" as const }] };
    const shelf = [{ target: { kind: "hld_feature" as const, featureId: earlier }, note: null, until: null }];
    const state = factoryState({ shelf } as never);
    rerender(<HldDocumentLayout hld={{ ...hld, gaps: load(decided), state: load(state) }}>doc</HldDocumentLayout>);
    await open();
    expect(menuLabels()).toEqual(["Plan this with @planner", "Remove decision", "Take off the shelf"]);
  });

  it("HLE-FR-ESMW: the header switches between the outline and the Gaps view, with the count of its rows", async () => {
    const hld = hldEditor();
    render(<HldDocumentLayout hld={hld}>doc</HldDocumentLayout>);
    const gapsTab = screen.getByRole("tab", { name: /Gaps/ });
    expect(gapsTab).toHaveTextContent("Gaps2");
    expect(screen.getByRole("tab", { name: "Outline" })).toHaveAttribute("aria-selected", "true");
    await userEvent.click(gapsTab);
    expect(hld.setView).toHaveBeenCalledWith("gaps");
  });

  it("HLE-FR-QMTB, HLE-FR-HCWD, HLE-FR-ZNFJ: a row of the Gaps view goes to its part and offers its choices", async () => {
    const data = { ...gaps(), missingDecisions: ["Gone"] };
    const hld = hldEditor({ view: "gaps", gaps: load(data) });
    render(<HldDocumentLayout hld={hld}>doc</HldDocumentLayout>);
    const none = within(screen.getByRole("region", { name: "No ticket" }));
    await userEvent.click(none.getByRole("button", { name: "FA-3 Alerts" }));
    expect(hld.activate).toHaveBeenCalledWith("docs/HLD.md", "FA-3");
    await userEvent.click(none.getByRole("button", { name: "No ticket needed" }));
    await userEvent.click(within(screen.getByRole("region", { name: "Not in the HLD" })).getByRole("button", { name: "Remove decision" }));
    expect(decisions()).toEqual([
      { part: "FA-3", decision: "no_ticket" },
      { part: "Gone", decision: null },
    ]);
    await userEvent.click(none.getByRole("button", { name: "Put on the shelf…" }));
    expect(screen.getByRole("dialog", { name: "Put FA-3 on the shelf" })).toHaveTextContent("Work that is in the plan already goes on.");
  });

  it("HLE-FR-QMTB, HLE-FR-ZNFJ: a business feature that the check reports stands one time, is marked, and is restored", async () => {
    const finding = { kind: "no_ticket" as const, part: "Export", text: "No ticket delivers it." };
    const reported = {
      ...gaps(),
      unplanned: ["Export"],
      changedSincePlanned: [],
      findings: [finding],
      checkedAt: "2026-12-20T09:00:00Z",
    };
    const hld = hldEditor({ view: "gaps", gaps: load(reported) });
    hld.index.files[0].parts.push({ key: "Export", kind: "feature", requirementId: null, title: "Export", section: null, line: 20, level: null, textHash: "h9", tickets: [] });
    const { rerender } = render(<HldDocumentLayout hld={hld}>doc</HldDocumentLayout>);
    expect(screen.queryByRole("region", { name: "No ticket" })).toBeNull();
    expect(screen.getByRole("tab", { name: /Gaps/ })).toHaveTextContent("Gaps1");
    await userEvent.click(within(screen.getByRole("region", { name: "From the last check" })).getByRole("button", { name: "No ticket needed" }));

    const marked = { ...reported, unplanned: [], findings: [], decisions: [{ part: "Export", decision: "no_ticket" as const }] };
    rerender(<HldDocumentLayout hld={{ ...hld, gaps: load(marked) }}>doc</HldDocumentLayout>);
    expect(outline()).toHaveTextContent("No gaps");
    const decided = within(screen.getByRole("region", { name: "Decided" }));
    expect(decided.getByRole("button", { name: /Export/ })).toHaveTextContent("ExportNo ticket needed");
    await userEvent.click(decided.getByRole("button", { name: "Remove decision" }));
    expect(decisions()).toEqual([
      { part: "Export", decision: "no_ticket" },
      { part: "Export", decision: null },
    ]);
  });

  it.each([
    ["after a check", "2026-12-20T09:00:00Z", "No gaps"],
    ["before a check", null, "No check ran yet. Text with no requirement ID needs a check to show its gaps."],
  ])("HLE-FR-QMTB: with no row %s the view says so", (_case, checkedAt, sentence) => {
    const empty = { ...gaps(), unplanned: [], changedSincePlanned: [], checkedAt };
    render(<HldDocumentLayout hld={hldEditor({ view: "gaps", gaps: load(empty) })}>doc</HldDocumentLayout>);
    expect(outline()).toHaveTextContent(sentence);
  });

  it("HLE-FR-MJHZ, HLE-FR-RKBB, HLE-FR-UDGS: the footer holds Decompose and Analyze gaps, and the conversion where it applies", async () => {
    const hld = hldEditor();
    const { rerender } = render(<HldDocumentLayout hld={hld}>doc</HldDocumentLayout>);
    await userEvent.click(screen.getByRole("button", { name: "Decompose with @planner…" }));
    expect(hld.decompose).toHaveBeenCalledTimes(1);
    await userEvent.click(screen.getByRole("button", { name: "Analyze gaps with @planner…" }));
    expect(hld.analyzeGaps).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("button", { name: "Convert HLD IDs…" })).toBeNull();
    const legacy = { ...hld, index: { ...hld.index, legacyIds: true } };
    rerender(<HldDocumentLayout hld={legacy}>doc</HldDocumentLayout>);
    await userEvent.click(screen.getByRole("button", { name: "Convert HLD IDs…" }));
    // The dialog stays after the conversion removes the button.
    rerender(<HldDocumentLayout hld={hld}>doc</HldDocumentLayout>);
    await userEvent.click(screen.getByRole("button", { name: "conversion dialog" }));
    expect(screen.queryByRole("button", { name: "conversion dialog" })).toBeNull();
  });

  it("HLE-FR-TVLF: the context menu of a selection plans it; with no selection the system menu stays", async () => {
    const run = vi.fn();
    const hld = hldEditor();
    const { rerender } = render(<HldDocumentLayout hld={hld}><textarea aria-label="doc" /></HldDocumentLayout>);
    expect(fireEvent.contextMenu(screen.getByLabelText("doc"))).toBe(true);
    expect(screen.queryByRole("menu")).toBeNull();
    rerender(
      <HldDocumentLayout hld={{ ...hld, selectionPlan: () => ({ text: "x", plan: run }) }}>
        <textarea aria-label="doc" />
      </HldDocumentLayout>,
    );
    expect(fireEvent.contextMenu(screen.getByLabelText("doc"))).toBe(false);
    await userEvent.click(screen.getByRole("menuitem", { name: "Plan this with @planner" }));
    expect(run).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("menu")).toBeNull();
  });

  it("HLE-FR-WLMF: the toolbar control hides and shows the outline", async () => {
    const onToggle = vi.fn();
    render(<ActionCluster dirty={false} hldOutline={{ hidden: false, onToggle }} />);
    await userEvent.click(screen.getByRole("button", { name: "Hide the HLD outline" }));
    expect(onToggle).toHaveBeenCalled();
    cleanup();
    render(<HldDocumentLayout hld={hldEditor({ outlineHidden: true })}>doc</HldDocumentLayout>);
    expect(screen.queryByTestId("hld-outline")).toBeNull();
    expect(screen.getByText("doc")).toBeInTheDocument();
  });
});

describe("trace band", () => {
  it.each([
    ["no part selected", null, false],
    ["a requirement with no link", "FA-3", true],
    ["a part that a ticket links", "Product", true],
  ])("HLE-FR-ZQZR: with %s the band shows where it applies", (_name, selected, shows) => {
    render(<HldDocumentLayout hld={hldEditor({ selected })}>doc</HldDocumentLayout>);
    expect(screen.queryByTestId("hld-trace-band") !== null).toBe(shows);
  });

  it("HLE-FR-ZQZR: the band shows the breadcrumb, the name and title, and the counts, and plans the part", async () => {
    const hld = hldEditor({ selected: "FA-1" });
    render(<HldDocumentLayout hld={hld}>doc</HldDocumentLayout>);
    const band = screen.getByTestId("hld-trace-band");
    expect(band).toHaveTextContent("HLD.md › Product");
    expect(band).toHaveTextContent("FA-1 Capture");
    expect(within(band).getAllByRole("button").map((b) => b.textContent)).toEqual([
      "1 roadmap item",
      "1 task",
      "0 runs",
      "0 merged",
      "off-HLD 1",
      "Plan this with @planner",
    ]);
    await userEvent.click(within(band).getByRole("button", { name: "Plan this with @planner" }));
    expect(hld.planPart).toHaveBeenCalledWith("docs/HLD.md", "FA-1");
  });

  it("HLE-FR-JAHM, CRA-FR-TSGD: a count expands its rows, and a row opens its surface", async () => {
    render(<HldDocumentLayout hld={hldEditor({ selected: "FA-1" })}>doc</HldDocumentLayout>);
    await userEvent.click(screen.getByRole("button", { name: "1 task" }));
    const list = screen.getByRole("list", { name: "1 task" });
    expect(within(list).getByRole("button")).toHaveTextContent("BetaTokenizeawaiting merge");
    await userEvent.click(within(list).getByRole("button"));
    // CRA-FR-TSGD: a task route opens the task tab.
    await waitFor(() =>
      expect(routes.openTab).toHaveBeenCalledWith(expect.objectContaining({ kind: "change_request" }), "Task"),
    );
    expect(screen.queryByRole("list", { name: "1 task" })).toBeNull();
  });

  it("HLE-FR-JAHM, RMP-FR-VHAE: a roadmap item opens the full feature view of the plan feature", async () => {
    render(<HldDocumentLayout hld={hldEditor({ selected: "FA-1" })}>doc</HldDocumentLayout>);
    await userEvent.click(screen.getByRole("button", { name: "1 roadmap item" }));
    await userEvent.click(within(screen.getByRole("list", { name: "1 roadmap item" })).getByRole("button"));
    expect(routes.openTab).toHaveBeenCalledWith({ kind: "plan_feature", itemId: "f1" }, "Feature");
  });
});

describe("discussion column", () => {
  it("HLE-FR-BABV: the chip of the composer follows the selected part, the message names it, and the author can remove it", async () => {
    let about = (body: string) => body;
    function Subject({ selected }: { selected: string | null }) {
      const subject = useHldSubject(hldEditor({ selected }));
      about = subject.about;
      return <>{subject.chip}</>;
    }
    const { rerender } = render(<Subject selected={null} />);
    expect(screen.queryByTestId("composer-subject")).toBeNull();
    expect(about("Why?")).toBe("Why?");
    rerender(<Subject selected="FA-1" />);
    expect(screen.getByTestId("composer-subject")).toHaveTextContent("FA-1 Capture");
    expect(about("Why?")).toBe("> *About FA-1 Capture*\n\nWhy?");
    // The author removes it, and it comes back for the next selection.
    await userEvent.click(within(screen.getByTestId("composer-subject")).getByRole("button"));
    expect(screen.queryByTestId("composer-subject")).toBeNull();
    expect(about("Why?")).toBe("Why?");
    rerender(<Subject selected="FA-2" />);
    rerender(<Subject selected="FA-1" />);
    expect(screen.getByTestId("composer-subject")).toHaveTextContent("FA-1 Capture");
  });

  it("HLE-FR-AIDV: a new discussion addresses the architect first, unless it names an agent", () => {
    expect(addressed("Is FA-1 clear?", "architect")).toBe("@architect Is FA-1 clear?");
    expect(addressed("@planner is FA-1 planned?", "architect")).toBe("@planner is FA-1 planned?");
    expect(addressed("Text", null)).toBe("Text");
  });
});

describe("tab strip", () => {
  it("HLE-FR-ATND: the tab of a file that load_hld_index lists carries the chip `HLD`; another Markdown file does not", async () => {
    render(
      <TabStrip
        tabs={[
          DASHBOARD_TAB,
          { id: "art:docs/HLD.md", label: "HLD.md", artifactId: "docs/HLD.md" },
          { id: "art:docs/other.md", label: "other.md", artifactId: "docs/other.md" },
        ]}
        activeId="art:docs/HLD.md"
        onActivate={() => {}}
        onClose={() => {}}
        onHome={() => {}}
      />,
    );
    await waitFor(() => expect(screen.getByTitle("HLD.md").querySelector('.chip-type[data-type="hld"]')).toHaveTextContent("HLD"));
    expect(screen.getByTitle("other.md").querySelector('.chip-type[data-type="hld"]')).toBeNull();
  });
});
