/**
 * The HLD parts of the Editor tab of an HLD file (`HLE-hld-editor.md`): the
 * outline, the HLD tree, the trace band, the subject of the next message, the
 * addressee, the outline toggle, and the `HLD` chip of the tab strip.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invokeMock(...args) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));

import { TabStrip } from "../../TabStrip";
import { DASHBOARD_TAB } from "../../../hooks/shell/tabRecords";
import { resetLogBufferForTest } from "../../../logging";
import { configureFactoryShell, resetFactoryTabsForTest, type FactoryShellRoutes } from "../../../state/factoryTabs";
import { resetHldIndexForTest } from "../../../state/hldIndex";
import { factoryState, gaps, hldIndex, plan } from "../../../test/factoryFixtures";
import type { HldTrace } from "../../../types";
import { ActionCluster } from "../toolbar";
import { addressed, HldDocumentLayout, useHldSubject } from "./HldLayout";
import type { HldEditor } from "./useHldEditor";

const trace: HldTrace = {
  feature: { id: "FA-1", title: "Capture", path: "docs/HLD.md", line: 3, textHash: "h1" },
  items: [{ itemId: "f1", kind: "feature", name: "Card capture", status: "waiting" }],
  changeRequests: [{ itemId: "t1", changeRequest: { kind: "draft", draftId: "d-t1" } }],
  runs: [],
  commits: [],
};

const load = <T,>(data: T | null, error: string | null = null) => ({ data, error, refresh: vi.fn() });

function hldEditor(over: Partial<HldEditor> = {}): HldEditor {
  const index = hldIndex();
  index.files[0].features[0].capability = "Factory";
  index.files[0].features[1].capability = "Factory";
  return {
    path: "docs/HLD.md",
    file: index.files[0],
    index,
    gaps: load(gaps()),
    state: load(factoryState({ items: [...factoryState().items.slice(0, 8)] })),
    plan: load(plan()),
    trace: load(trace),
    selected: null,
    select: vi.fn(),
    activate: vi.fn(),
    gapsOnly: false,
    setGapsOnly: vi.fn(),
    outlineHidden: false,
    toggleOutline: vi.fn(),
    hunks: new Map([["FA-2", ["h1", "h2"]]]),
    revealHunk: vi.fn(),
    planner: "planner",
    architect: "architect",
    decompose: vi.fn(),
    planFeature: vi.fn(),
    selectionPlan: vi.fn(() => null),
    analyzeGaps: vi.fn(),
    openSpecification: vi.fn(),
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

describe("HLD outline", () => {
  it("HLE-FR-UTAO: with several HLD files the outline is a tree in settings order, with name, component, count; the open file is expanded", async () => {
    render(<HldDocumentLayout hld={hldEditor()}>doc</HldDocumentLayout>);
    const nodes = within(outline()).getAllByRole("button", { name: /HLD\.md/ });
    expect(nodes.map((n) => n.textContent)).toEqual(["▾HLD.mddesktop3", "▸HLD.mdserver1"]);
    expect(within(outline()).queryByText("Refund API")).toBeNull();
    await userEvent.click(nodes[1]);
    expect(within(outline()).getByText("Refund API")).toBeInTheDocument();
  });

  it("HLE-FR-WXMB, HLE-FR-RVOZ: each feature shows its ID, title, state dot, and gap badges", () => {
    render(<HldDocumentLayout hld={hldEditor()}>doc</HldDocumentLayout>);
    const fa1 = screen.getByTestId("hld-feature-FA-1");
    expect(fa1).toHaveTextContent("FA-1Capture");
    expect(fa1.querySelector('[data-dot="ok"]')).not.toBeNull();
    // FA-2's items: f3 approved and waiting; t4 awaiting the author. None runs.
    expect(screen.getByTestId("hld-feature-FA-2").querySelector('[data-dot="ok"]')).not.toBeNull();
    const fa3 = screen.getByTestId("hld-feature-FA-3");
    expect(fa3.querySelector("[data-dot]")).toBeNull();
    expect(within(fa3).getByText("no plan")).toHaveClass("badge", "badge--warn");
    expect(within(screen.getByText("FA-1").closest("section")!).getByText("Factory")).toBeInTheDocument();
  });

  it("HLE-FR-RVOZ: a feature whose citing item runs shows the live dot", () => {
    const state = factoryState();
    state.items = state.items.map((i) => (i.itemId === "t2" ? { ...i, status: "running" } : i));
    render(<HldDocumentLayout hld={hldEditor({ state: load(state) })}>doc</HldDocumentLayout>);
    expect(screen.getByTestId("hld-feature-FA-1").querySelector('[data-dot="live"]')).not.toBeNull();
  });

  it("HLE-FR-NYCS: a feature with pending hunks shows `N hunks`; activating it reveals the first hunk", async () => {
    const hld = hldEditor();
    render(<HldDocumentLayout hld={hld}>doc</HldDocumentLayout>);
    await userEvent.click(screen.getByRole("button", { name: "2 hunks" }));
    expect(hld.revealHunk).toHaveBeenCalledWith("h1");
  });

  it("HLE-FR-PNUW, HLE-FR-MKCV: activating a feature selects it in its file; a feature of another file names that file", async () => {
    const hld = hldEditor();
    render(<HldDocumentLayout hld={hld}>doc</HldDocumentLayout>);
    await userEvent.click(screen.getByTestId("hld-feature-FA-2"));
    expect(hld.activate).toHaveBeenCalledWith("docs/HLD.md", "FA-2");
    await userEvent.click(screen.getByRole("button", { name: /server/ }));
    await userEvent.click(screen.getByTestId("hld-feature-SV-1"));
    expect(hld.activate).toHaveBeenCalledWith("server/HLD.md", "SV-1");
  });

  it("HLE-FR-ESMW: the Gaps filter is a toggle of the header, and with it on only the features with a badge show", async () => {
    const hld = hldEditor();
    const { rerender } = render(<HldDocumentLayout hld={hld}>doc</HldDocumentLayout>);
    const gapsButton = screen.getByRole("button", { name: "Gaps" });
    expect(gapsButton).toHaveAttribute("aria-pressed", "false");
    await userEvent.click(gapsButton);
    expect(hld.setGapsOnly).toHaveBeenCalledWith(true);
    rerender(<HldDocumentLayout hld={{ ...hld, gapsOnly: true }}>doc</HldDocumentLayout>);
    expect(screen.queryByTestId("hld-feature-FA-1")).toBeNull();
    expect(screen.getByTestId("hld-feature-FA-3")).toBeInTheDocument();
  });

  it("HLE-FR-NKEA: each copy of a duplicated ID shows `duplicate ID` with the other places in its tooltip", () => {
    const hld = hldEditor();
    hld.index.duplicates = [{ id: "FA-1", path: "server/HLD.md", line: 9 }];
    render(<HldDocumentLayout hld={hld}>doc</HldDocumentLayout>);
    expect(within(screen.getByTestId("hld-feature-FA-1")).getByText("duplicate ID")).toHaveAttribute("title", "Also at server/HLD.md:9");
  });

  it("HLE-FR-RVOZ, HLE-FR-MJHZ: a specified feature shows a quiet badge and is not counted as unplanned", () => {
    const base = hldEditor();
    const specified = { ...gaps(), unplanned: [], specified: ["FA-3"] };
    render(<HldDocumentLayout hld={{ ...base, gaps: { ...base.gaps, data: specified } }}>doc</HldDocumentLayout>);
    const fa3 = within(screen.getByTestId("hld-feature-FA-3"));
    expect(fa3.getByText("specified")).not.toHaveClass("badge--warn");
    expect(fa3.queryByText("no plan")).toBeNull();
    expect(outline()).toHaveTextContent("0 features are not planned");
  });

  it("HLE-FR-MJHZ, HLE-FR-RKBB, HLE-FR-UDGS: the footer holds the legend, the count of the unplanned features, Decompose, and Analyze gaps", async () => {
    const hld = hldEditor();
    render(<HldDocumentLayout hld={hld}>doc</HldDocumentLayout>);
    expect(outline()).toHaveTextContent("planned");
    expect(outline()).toHaveTextContent("in runs");
    expect(outline()).toHaveTextContent("1 feature is not planned");
    await userEvent.click(screen.getByRole("button", { name: "Decompose with @planner…" }));
    expect(hld.decompose).toHaveBeenCalledTimes(1);
    await userEvent.click(screen.getByRole("button", { name: "Analyze gaps with @planner…" }));
    expect(hld.analyzeGaps).toHaveBeenCalledTimes(1);
  });

  it("HLE-FR-JWKE, HLE-FR-BNYR: the specifications with no HLD line are one closed group that the Gaps filter keeps; a row opens its file", async () => {
    const base = hldEditor({ gapsOnly: true });
    const withSpecs = { ...gaps(), offHldSpecifications: ["specs/ui/TRM-terminals.md", "specs/core/PLG-plugins.md"] };
    const { rerender } = render(<HldDocumentLayout hld={{ ...base, gaps: load(withSpecs) }}>doc</HldDocumentLayout>);
    const head = screen.getByRole("button", { name: /Not in the HLD/ });
    expect(head).toHaveAttribute("aria-expanded", "false");
    expect(head).toHaveTextContent("Not in the HLD2");
    expect(screen.queryByText("TRM-terminals.md")).toBeNull();
    await userEvent.click(head);
    const row = screen.getByRole("button", { name: "TRM-terminals.md" });
    expect(row).toHaveAttribute("title", "specs/ui/TRM-terminals.md");
    await userEvent.click(row);
    expect(base.openSpecification).toHaveBeenCalledWith("specs/ui/TRM-terminals.md");
    rerender(<HldDocumentLayout hld={base}>doc</HldDocumentLayout>);
    expect(screen.queryByTestId("hld-off-hld")).toBeNull();
  });

  it("HLE-FR-TVLF, HLE-FR-TQZX: the row menu and the trace band plan the feature; the menu copies its ID", async () => {
    const writeText = vi.fn(async () => {});
    vi.stubGlobal("navigator", Object.assign(Object.create(window.navigator), { clipboard: { writeText } }));
    const hld = hldEditor({ selected: "FA-1" });
    render(<HldDocumentLayout hld={hld}>doc</HldDocumentLayout>);
    await userEvent.click(within(screen.getByTestId("hld-trace-band")).getByRole("button", { name: "Plan this with @planner" }));
    expect(hld.planFeature).toHaveBeenLastCalledWith(hld.file, "FA-1");
    await userEvent.click(screen.getByRole("button", { name: "Actions of FA-2" }));
    expect(screen.getAllByRole("menuitem").map((i) => i.textContent)).toEqual(["Plan this with @planner", "Copy ID", "Put on the shelf…"]);
    await userEvent.click(screen.getByRole("menuitem", { name: "Plan this with @planner" }));
    expect(hld.planFeature).toHaveBeenLastCalledWith(hld.file, "FA-2");
    await userEvent.click(screen.getByRole("button", { name: "Actions of FA-2" }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Copy ID" }));
    expect(writeText).toHaveBeenCalledWith("FA-2");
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
  it("HLE-FR-ZQZR: no feature selected shows no band; a selected feature shows its breadcrumb, ID, title, and counts", () => {
    const { rerender } = render(<HldDocumentLayout hld={hldEditor()}>doc</HldDocumentLayout>);
    expect(screen.queryByTestId("hld-trace-band")).toBeNull();
    rerender(<HldDocumentLayout hld={hldEditor({ selected: "FA-1" })}>doc</HldDocumentLayout>);
    const band = screen.getByTestId("hld-trace-band");
    expect(band).toHaveTextContent("HLD.md › Factory");
    expect(band).toHaveTextContent("FA-1 Capture");
    expect(within(band).getAllByRole("button").map((b) => b.textContent)).toEqual([
      "1 roadmap item",
      "1 change request",
      "0 runs",
      "0 merged",
      "off-HLD 1",
      "Plan this with @planner",
    ]);
  });

  it("HLE-FR-JAHM, CRA-FR-TSGD: a count expands its rows, and a row opens its surface", async () => {
    render(<HldDocumentLayout hld={hldEditor({ selected: "FA-1" })}>doc</HldDocumentLayout>);
    await userEvent.click(screen.getByRole("button", { name: "1 change request" }));
    const list = screen.getByRole("list", { name: "1 change request" });
    expect(within(list).getByRole("button")).toHaveTextContent("BetaTokenizeawaiting merge");
    await userEvent.click(within(list).getByRole("button"));
    // CRA-FR-TSGD: a change request route opens the change request tab.
    await waitFor(() =>
      expect(routes.openTab).toHaveBeenCalledWith(expect.objectContaining({ kind: "change_request" }), "Change request"),
    );
    expect(screen.queryByRole("list", { name: "1 change request" })).toBeNull();
  });

  it("HLE-FR-JAHM, RMP-FR-VHAE: a roadmap item opens the full feature view of the plan feature", async () => {
    render(<HldDocumentLayout hld={hldEditor({ selected: "FA-1" })}>doc</HldDocumentLayout>);
    await userEvent.click(screen.getByRole("button", { name: "1 roadmap item" }));
    await userEvent.click(within(screen.getByRole("list", { name: "1 roadmap item" })).getByRole("button"));
    expect(routes.openTab).toHaveBeenCalledWith({ kind: "plan_feature", itemId: "f1" }, "Feature");
  });
});

describe("discussion column", () => {
  it("HLE-FR-BABV: the chip of the composer follows the selected feature, the message names it, and the author can remove it", async () => {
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
