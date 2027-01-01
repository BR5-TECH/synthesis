/**
 * The HLD parts of an Editor tab, as the hook derives them
 * (`HLE-hld-editor.md`).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, renderHook, waitFor } from "@testing-library/react";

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

import { resetLogBufferForTest } from "../../../logging";
import { EditSessionStore } from "../../../state/editSessions";
import { configureFactoryShell, openHldFile, resetFactoryTabsForTest, type FactoryShellRoutes } from "../../../state/factoryTabs";
import { resetHldIndexForTest } from "../../../state/hldIndex";
import { factoryState, gaps, hldIndex, PLAN_DOC } from "../../../test/factoryFixtures";
import type { HldIndex, ProjectAgent } from "../../../types";
import type { EditorReview } from "../props";
import type { DocumentOutline } from "../useDocumentOutline";
import { resetActiveHldEditorForTest, useActiveHldEditor } from "./activeHldEditor";
import { useHldEditor } from "./useHldEditor";

const SOURCE = [
  "## Factory",
  "",
  "- **FA-1 Capture.** The card is captured.",
  "- **FA-2 Payouts.** Funds reach the merchant.",
  "- **FA-3 Alerts.** An alert is sent.",
].join("\n");

const agent = (id: string, nickname: string): ProjectAgent =>
  ({ agent: { id, nickname }, scope: "project", availability: "ready" }) as unknown as ProjectAgent;
const AGENTS = [agent("a1", "claude"), agent("a2", "architect"), agent("a3", "planner")];

const HEADINGS: DocumentOutline = { subscribe: () => () => {}, getSnapshot: () => [], reveal: () => {} };

let index: HldIndex;
let routes: { [K in keyof FactoryShellRoutes]: ReturnType<typeof vi.fn> };
let textarea: HTMLTextAreaElement;

function emit(name: string) {
  (listeners[name] ?? []).forEach((h) => h({ payload: {} } as never));
}

beforeEach(() => {
  resetLogBufferForTest();
  resetFactoryTabsForTest();
  resetHldIndexForTest();
  resetActiveHldEditorForTest();
  for (const k in listeners) delete listeners[k];
  index = hldIndex();
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string, args: Record<string, unknown> = {}) => {
    switch (cmd) {
      case "append_log_records":
        return Promise.resolve();
      case "load_hld_index":
        return Promise.resolve(index);
      case "load_hld_gaps":
        return Promise.resolve({ ...gaps(), linked: [{ featureId: "FA-1", itemIds: ["f1", "t1"] }] });
      case "get_factory_state":
        return Promise.resolve(factoryState({ roles: { planning: "a3", floor: null, reconcile: null, architecture: "a2" } }));
      case "get_delivery_source":
        return Promise.resolve({ kind: "file", flowId: "plan.flow.md", path: "plan.flow.md" });
      case "load_artifact_contents_by_id":
        return Promise.resolve({ body: JSON.stringify(PLAN_DOC), checksum: "c" });
      case "load_hld_trace":
        return Promise.resolve({ feature: { id: args.featureId, title: "", path: "docs/HLD.md", line: 1, textHash: "" }, items: [], tasks: [], runs: [], commits: [] });
      case "open_factory_discussion":
        return Promise.resolve({ id: "disc-r" });
      default:
        return Promise.reject(new Error(`unexpected ${cmd}`));
    }
  });
  routes = { openTab: vi.fn(), relabel: vi.fn(), close: vi.fn(), openFile: vi.fn(), openRun: vi.fn(), openRuns: vi.fn(), showPlanItem: vi.fn() };
  configureFactoryShell(routes as unknown as FactoryShellRoutes);
  textarea = document.createElement("textarea");
  textarea.value = SOURCE;
  textarea.scrollTo = vi.fn();
  document.body.appendChild(textarea);
});
afterEach(() => {
  cleanup();
  textarea.remove();
});

const review = (hunks: Partial<EditorReview["hunks"][number]>[]): EditorReview =>
  ({
    proposalId: "p1",
    hunks: hunks.map((h, i) => ({ id: `h${i}`, kind: "replace", state: "pending", before: "", after: "", lead: "", hint: 0, lost: false, position: i + 1, total: hunks.length, agent: "a", ...h })),
    focused: null,
    busy: false,
    onFocus: vi.fn(),
    onReveal: vi.fn(),
    onAccept: vi.fn(),
    onReject: vi.fn(),
    onDiscuss: vi.fn(),
    onEdit: vi.fn(),
    onPlaced: vi.fn(),
  }) as unknown as EditorReview;

function useHld(artifactId: string, extra: { enabled?: boolean; review?: EditorReview; sessions?: EditSessionStore } = {}) {
  return renderHook(
    (props: { artifactId: string }) =>
      useHldEditor({
        artifactId: props.artifactId,
        enabled: extra.enabled ?? true,
        editor: null,
        mode: "text",
        source: SOURCE,
        sourceRef: { current: textarea },
        headings: HEADINGS,
        review: extra.review,
        agents: AGENTS,
        sessions: extra.sessions ?? new EditSessionStore(),
      }),
    { initialProps: { artifactId } },
  );
}

describe("useHldEditor", () => {
  it("HLE-FR-ATND: only a file that load_hld_index lists gets the HLD parts, and only in an Editor tab", async () => {
    const hld = useHld("docs/HLD.md");
    await waitFor(() => expect(hld.result.current?.file.path).toBe("docs/HLD.md"));
    const other = useHld("docs/other.md");
    expect(other.result.current).toBeNull();
    const reader = useHld("docs/HLD.md", { enabled: false });
    expect(reader.result.current).toBeNull();
  });

  it("HLE-FR-TVLF, HLE-FR-AIDV: the slot agents come from the roles of the Factory state", async () => {
    const { result } = useHld("docs/HLD.md");
    await waitFor(() => expect(result.current?.planner).toBe("planner"));
    expect(result.current?.architect).toBe("architect");
  });

  it("HLE-FR-PNUW: moving the caret into a part selects it, and out of each part selects none", async () => {
    const { result } = useHld("docs/HLD.md");
    await waitFor(() => expect(result.current).toBeTruthy());
    const moveTo = (offset: number) =>
      act(() => {
        textarea.setSelectionRange(offset, offset);
        textarea.dispatchEvent(new Event("keyup"));
      });
    moveTo(SOURCE.indexOf("Funds"));
    expect(result.current?.selected).toBe("FA-2");
    moveTo(0);
    expect(result.current?.selected).toBeNull();
  });

  it("HPN-FR-MKCV, HPN-FR-ZHWE: the tab gives its file and its selection to the HLD panel, and takes them back", async () => {
    const panel = renderHook(() => useActiveHldEditor());
    const { result, unmount } = useHld("docs/HLD.md");
    await waitFor(() => expect(panel.result.current?.path).toBe("docs/HLD.md"));
    act(() => panel.result.current!.reveal("FA-3"));
    expect(result.current?.selected).toBe("FA-3");
    expect(panel.result.current?.selected).toBe("FA-3");
    expect(textarea.selectionStart).toBe(SOURCE.indexOf("- **FA-3"));
    unmount();
    expect(panel.result.current).toBeNull();
  });

  it("HPN-FR-MKCV, HPN-FR-HCWD: the request of the opening selects its part", async () => {
    openHldFile("docs/HLD.md", { featureId: "FA-2" });
    const { result } = useHld("docs/HLD.md");
    await waitFor(() => expect(result.current?.selected).toBe("FA-2"));
  });

  it("HLE-FR-FJSB: the loaders read again on their events, and a part that is gone clears the selection", async () => {
    const { result } = useHld("docs/HLD.md");
    await waitFor(() => expect(result.current?.gaps.data).toBeTruthy());
    act(() => {
      const at = SOURCE.indexOf("An alert");
      textarea.setSelectionRange(at, at);
      textarea.dispatchEvent(new Event("keyup"));
    });
    await waitFor(() => expect(invokeMock.mock.calls.filter((c) => c[0] === "load_hld_trace")).toHaveLength(1));
    // HLE-FR-FJSB: the trace of the selected part follows the events too.
    act(() => emit("factory-changed"));
    await waitFor(() => expect(invokeMock.mock.calls.filter((c) => c[0] === "load_hld_trace")).toHaveLength(2));
    const gapsReads = () => invokeMock.mock.calls.filter((c) => c[0] === "load_hld_gaps").length;
    const before = gapsReads();
    index = { ...index, files: [{ ...index.files[0], parts: index.files[0].parts.filter((p) => p.key !== "FA-3") }, index.files[1]] };
    act(() => {
      emit("hld-index-changed");
      emit("factory-changed");
    });
    await waitFor(() => expect(result.current?.selected).toBeNull());
    expect(gapsReads()).toBeGreaterThan(before);
  });

  it("HLE-FR-BUSC: the chip line of a hunk that changes a linked part", async () => {
    const shown = review([{ before: "The card is captured." }, { before: "An alert is sent." }]);
    const { result } = useHld("docs/HLD.md", { review: shown });
    await waitFor(() => expect(result.current?.gaps.data).toBeTruthy());
    expect(result.current?.chipNote("h0")).toBe("2 plan items link FA-1. After you accept, they show as changed.");
    expect(result.current?.chipNote("h1")).toBeNull();
  });
});
