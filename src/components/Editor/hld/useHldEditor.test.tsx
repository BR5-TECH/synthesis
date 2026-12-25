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
import { getDiscussionSession } from "../../../state/discussionSession";
import { configureFactoryShell, openHldFile, resetFactoryTabsForTest, type FactoryShellRoutes } from "../../../state/factoryTabs";
import { resetHldIndexForTest } from "../../../state/hldIndex";
import { factoryState, gaps, hldIndex, PLAN_DOC } from "../../../test/factoryFixtures";
import type { HldIndex, ProjectAgent } from "../../../types";
import type { EditorReview } from "../props";
import { resetHldOutlinesForTest, useHldEditor } from "./useHldEditor";

const SOURCE = [
  "### Factory",
  "",
  "- **FA-1 Capture.** The card is captured.",
  "- **FA-2 Payouts.** Funds reach the merchant.",
  "- **FA-3 Alerts.** An alert is sent.",
].join("\n");

const agent = (id: string, nickname: string): ProjectAgent =>
  ({ agent: { id, nickname }, scope: "project", availability: "ready" }) as unknown as ProjectAgent;
const AGENTS = [agent("a1", "claude"), agent("a2", "architect"), agent("a3", "planner")];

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
  resetHldOutlinesForTest();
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
        return Promise.resolve(gaps());
      case "get_factory_state":
        return Promise.resolve(factoryState({ roles: { planning: "a3", floor: null, reconcile: null, architecture: "a2" } }));
      case "get_delivery_source":
        return Promise.resolve({ kind: "file", flowId: "plan.flow.md", path: "plan.flow.md" });
      case "load_artifact_contents_by_id":
        return Promise.resolve({ body: JSON.stringify(PLAN_DOC), checksum: "c" });
      case "load_hld_trace":
        return Promise.resolve({ feature: { id: args.featureId, title: "", path: "docs/HLD.md", line: 1, textHash: "" }, items: [], changeRequests: [], runs: [], commits: [] });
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

  it("HLE-FR-MJHZ, HLE-FR-AIDV: the slot agents come from the roles of the Factory state", async () => {
    const { result } = useHld("docs/HLD.md");
    await waitFor(() => expect(result.current?.planner).toBe("planner"));
    expect(result.current?.architect).toBe("architect");
  });

  it("HLE-FR-PNUW: moving the caret into a feature selects it", async () => {
    const { result } = useHld("docs/HLD.md");
    await waitFor(() => expect(result.current).toBeTruthy());
    act(() => {
      textarea.setSelectionRange(SOURCE.indexOf("Funds"), SOURCE.indexOf("Funds"));
      textarea.dispatchEvent(new Event("keyup"));
    });
    expect(result.current?.selected).toBe("FA-2");
    act(() => result.current!.activate("docs/HLD.md", "FA-3"));
    expect(result.current?.selected).toBe("FA-3");
    expect(textarea.selectionStart).toBe(SOURCE.indexOf("- **FA-3"));
  });

  it("HLE-FR-MKCV, HLE-FR-BNYR: a feature of another file, and a specification that is not in the HLD, open their file", async () => {
    const { result } = useHld("docs/HLD.md");
    await waitFor(() => expect(result.current).toBeTruthy());
    act(() => result.current!.activate("server/HLD.md", "SV-1"));
    expect(routes.openFile).toHaveBeenCalledWith("server/HLD.md");
    act(() => result.current!.openSpecification("specs/a.md"));
    expect(routes.openFile).toHaveBeenLastCalledWith("specs/a.md");
  });

  it("HLE-FR-ESMW, HLE-FR-MKCV: the request of the opening turns the Gaps filter on and selects its feature", async () => {
    openHldFile("docs/HLD.md", { gapFilter: true, featureId: "FA-2" });
    const { result } = useHld("docs/HLD.md");
    await waitFor(() => expect(result.current?.gapsOnly).toBe(true));
    expect(result.current?.selected).toBe("FA-2");
  });

  it("HLE-FR-FJSB: the loaders read again on their events, and a feature that is gone clears the selection", async () => {
    const { result } = useHld("docs/HLD.md");
    await waitFor(() => expect(result.current).toBeTruthy());
    act(() => result.current!.select("FA-3"));
    await waitFor(() => expect(invokeMock.mock.calls.filter((c) => c[0] === "load_hld_trace")).toHaveLength(1));
    const gapsReads = () => invokeMock.mock.calls.filter((c) => c[0] === "load_hld_gaps").length;
    const before = gapsReads();
    index = { ...index, files: [{ ...index.files[0], features: index.files[0].features.filter((f) => f.id !== "FA-3") }, index.files[1]] };
    act(() => {
      emit("hld-index-changed");
      emit("factory-changed");
    });
    await waitFor(() => expect(result.current?.selected).toBeNull());
    expect(gapsReads()).toBeGreaterThan(before);
  });

  it("HLE-FR-WLMF: the hidden state of the outline is restored per file", async () => {
    const { result, rerender } = useHld("docs/HLD.md");
    await waitFor(() => expect(result.current).toBeTruthy());
    act(() => result.current!.toggleOutline());
    expect(result.current?.outlineHidden).toBe(true);
    rerender({ artifactId: "server/HLD.md" });
    await waitFor(() => expect(result.current?.path).toBe("server/HLD.md"));
    expect(result.current?.outlineHidden).toBe(false);
    rerender({ artifactId: "docs/HLD.md" });
    await waitFor(() => expect(result.current?.outlineHidden).toBe(true));
  });

  it("HLE-FR-NYCS, HLE-FR-BUSC: the hunks of each feature, and the chip line of a hunk that changes a cited feature", async () => {
    const shown = review([{ before: "The card is captured." }, { before: "An alert is sent." }]);
    const { result } = useHld("docs/HLD.md", { review: shown });
    await waitFor(() => expect(result.current?.state.data).toBeTruthy());
    expect(result.current?.hunks.get("FA-1")).toEqual(["h0"]);
    expect(result.current?.chipNote("h0")).toBe("3 plan items cite FA-1. After you accept, they show as changed since planned.");
    expect(result.current?.chipNote("h1")).toBeNull();
    act(() => result.current!.revealHunk("h0"));
    expect(shown.onReveal).toHaveBeenCalledWith("h0");
  });

  it.each([
    ["HLE-FR-RKBB: Decompose", "decompose", "Propose the roadmap items for FA-3 of HLD.md."],
    ["HLE-FR-UDGS: Analyze gaps", "analyzeGaps", "Make a gap analysis of FA-3 of HLD.md against the specifications and the plan."],
  ] as const)("%s opens the roadmap proposal tab with the selected feature in the composer, and sends nothing", async (_name, action, draft) => {
    const { result } = useHld("docs/HLD.md");
    await waitFor(() => expect(result.current?.gaps.data).toBeTruthy());
    act(() => result.current!.select("FA-3"));
    await act(async () => {
      result.current![action]();
    });
    await waitFor(() => expect(routes.openTab).toHaveBeenCalledWith({ kind: "roadmap", discussionId: "disc-r", subject: null }, "Roadmap proposal"));
    expect(getDiscussionSession("disc-r").body).toBe(draft);
    expect(invokeMock.mock.calls.map((c) => c[0])).not.toContain("add_comment");
  });
});
