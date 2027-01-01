/**
 * The HLD parts of the Editor tab of an HLD file (`HLE-hld-editor.md`): the
 * context menu of a selection, the trace band, the subject of the next message,
 * the addressee, and the `HLD` chip of the tab strip.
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
    selected: null,
    planner: "planner",
    architect: "architect",
    planPart: vi.fn(),
    selectionPlan: vi.fn(() => null),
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

describe("context menu of a selection", () => {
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
