/**
 * The merge decision tab (`MGD-merge-decision.md`).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invokeMock(...args) }));
const listeners: Record<string, ((event: { payload: unknown }) => void)[]> = {};
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, handler: (event: { payload: unknown }) => void) => {
    (listeners[name] ??= []).push(handler);
    return () => {
      listeners[name] = (listeners[name] ?? []).filter((h) => h !== handler);
    };
  }),
}));
const openUrl = vi.fn(() => Promise.resolve());
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: (...args: unknown[]) => openUrl(...(args as [])) }));
const logInfo = vi.fn();
vi.mock("../../../logging", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../../logging")>();
  return { ...actual, logInfo: (...args: Parameters<typeof actual.logInfo>) => (logInfo(...args), actual.logInfo(...args)) };
});

import { resetLogBufferForTest } from "../../../logging";
import { resetAgentRegistry } from "../../../state/agentRegistry";
import { resetDiscussionColumns } from "../../../state/discussionColumn";
import { configureFactoryShell, resetFactoryTabsForTest, type FactoryShellRoutes } from "../../../state/factoryTabs";
import { currentMainBranchWrite, settleMainBranchWrite } from "../../../state/mainBranchWrite";
import { resetToasts, visibleToasts } from "../../../state/toasts";
import { factoryState, item, PLAN_DOC } from "../../../test/factoryFixtures";
import { mainGuard, scriptedReads } from "../../../test/mainBranchWriteFixtures";
import type { FactoryState, FactoryTabTarget, MergeWrite } from "../../../types";
import { FactoryTabView } from "./FactoryTabView";
import { MergeWriteRows } from "./MergeDecisionBar";

const TARGET: FactoryTabTarget = { kind: "merge", itemId: "t1" };

let state: FactoryState;
let run: Record<string, unknown>;
let mergeAnswer: () => Promise<unknown>;
let compareAnswer: () => Promise<unknown>;
let routes: { [K in keyof FactoryShellRoutes]: ReturnType<typeof vi.fn> };

const calls = (cmd: string) => invokeMock.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1] as Record<string, unknown>);

function emit(name: string, payload: unknown = {}) {
  act(() => (listeners[name] ?? []).forEach((h) => h({ payload })));
}

beforeEach(() => {
  resetLogBufferForTest();
  resetAgentRegistry();
  resetDiscussionColumns();
  resetFactoryTabsForTest();
  resetToasts();
  logInfo.mockClear();
  openUrl.mockClear();
  state = factoryState({
    items: [
      item("f1", "feature", { hld: ["FA-1"], changeRequest: null, status: "waiting" }),
      item("t1", "task", { hld: ["FA-1"], status: "awaiting_merge", runs: ["r-t1"], taskBranch: "factory/t1" }),
      item("t2", "task", { hld: ["FA-1"], status: "waiting", waitsOn: ["t1"] }),
    ],
    order: ["t1", "t2"],
  });
  run = {
    id: "r-t1",
    state: "completed",
    commits: ["c1", "c2"],
    observability: { passes: [{ pass: 1, status: "passed", verdict: "ready", findings: [] }] },
    proof: { state: "saved", path: ".synthesis/proofs/r-t1.html", size: 2048 },
  };
  mergeAnswer = () =>
    Promise.resolve({ result: "merged", commit: "abc", writes: [{ repository: "", branch: "main", files: 2, state: "merged", reason: null }] });
  compareAnswer = () => Promise.resolve({ branch: "factory/t1", kind: "local", base: "main", sameAsBase: false, files: [] });
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) => {
    switch (cmd) {
      case "append_log_records":
        return Promise.resolve();
      case "get_factory_state":
        return Promise.resolve(structuredClone(state));
      case "get_delivery_source":
        return Promise.resolve({ kind: "file", flowId: "plan.flow.md", path: "plan.flow.md" });
      case "load_artifact_contents_by_id":
        return Promise.resolve({ body: JSON.stringify(PLAN_DOC), checksum: "c" });
      case "get_graduation_run":
        return Promise.resolve(structuredClone(run));
      case "read_proof":
        return Promise.resolve({ path: ".synthesis/proofs/r-t1.html", html: "<html><head></head><body><a href='https://example.com/a'>a</a></body></html>", size: 2048 });
      case "list_branch_compare_files":
        return compareAnswer();
      case "merge_factory_task":
        return mergeAnswer();
      case "start_factory_runs":
        return Promise.resolve({ started: ["t1"], held: [], refused: [] });
      case "publish_proof":
        return Promise.resolve({ url: "https://org.github.io/proofs/r-t1.html" });
      case "restart_proof_step":
        return Promise.resolve(structuredClone(run));
      case "load_changes_panel_state":
        return Promise.resolve({ mode: "uncommitted", textFilter: "x" });
      case "save_changes_panel_state":
        return Promise.resolve();
      case "get_factory_discussion_context":
        return Promise.resolve({ slot: "floor", agent: null, entries: [{ kind: "isolation", label: "no source code", ref: null }] });
      case "list_discussions":
      case "list_project_agents":
      case "list_agent_turns":
        return Promise.resolve([]);
      default:
        return Promise.reject(new Error(`unexpected ${cmd}`));
    }
  });
  routes = { openTab: vi.fn(), relabel: vi.fn(), close: vi.fn(), openFile: vi.fn(), openRun: vi.fn(), openRuns: vi.fn(), showPlanItem: vi.fn(), openChanges: vi.fn() };
  configureFactoryShell(routes as unknown as FactoryShellRoutes);
});
afterEach(cleanup);

const renderTab = () => render(<FactoryTabView target={TARGET} />);
const bar = () => screen.findByTestId("mgd-decision-bar");

describe("the proof", () => {
  it("MGD-FR-CPMO, MGD-FR-JLTK: the label is Proof and the citation, the chip is DOC, and the header names the path and the size", async () => {
    renderTab();
    await waitFor(() => expect(routes.relabel).toHaveBeenCalledWith(TARGET, "Proof · FA-1 T1"));
    expect(screen.getByTestId("mgd-chip")).toHaveTextContent("DOC");
    expect(await screen.findByTestId("mgd-proof-path")).toHaveTextContent(".synthesis/proofs/r-t1.html · 2.0 KB");
    expect(calls("read_proof")).toEqual([{ runId: "r-t1" }]);
  });

  it("MGD-FR-FCUO: the proof renders in a frame with no script, under a line that says it is agent output", async () => {
    renderTab();
    const frame = await screen.findByTestId("proof-viewer-frame");
    expect(frame.getAttribute("sandbox")).not.toContain("allow-scripts");
    expect(frame.getAttribute("srcdoc")).toContain("default-src 'none'");
    expect(screen.getByTestId("merge-tab")).toHaveTextContent("Restricted viewer: agent output, scripts off");
    expect(screen.getByTestId("proof-viewer")).toHaveTextContent("This page is agent output.");
  });

  it("MGD-FR-VNKF: a web link of the proof asks first and names the address; Open opens it in the system browser", async () => {
    renderTab();
    const frame = (await screen.findByTestId("proof-viewer-frame")) as HTMLIFrameElement;
    const doc = frame.contentDocument!;
    doc.body.innerHTML = "<a href='https://example.com/a'>a</a>";
    fireEvent.load(frame);
    const link = doc.querySelector("a")!;
    const click = new MouseEvent("click", { bubbles: true, cancelable: true });
    link.dispatchEvent(click);
    expect(click.defaultPrevented).toBe(true);
    const confirm = await screen.findByTestId("mgd-link-confirm");
    expect(confirm).toHaveTextContent("Open https://example.com/a in the system browser?");
    expect(openUrl).not.toHaveBeenCalled();
    await userEvent.click(within(confirm).getByRole("button", { name: "Open" }));
    expect(openUrl).toHaveBeenCalledWith("https://example.com/a");
  });

  it("MGD-FR-VQTP: a run with no proof says so and offers Make the proof again; the merge stays available", async () => {
    run.proof = { state: "missing", error: "no_page" };
    renderTab();
    const missing = await screen.findByTestId("mgd-proof-missing");
    expect(missing).toHaveTextContent("no proof of delivery");
    await userEvent.click(within(missing).getByRole("button", { name: "Make the proof again" }));
    await waitFor(() => expect(calls("restart_proof_step")).toEqual([{ runId: "r-t1" }]));
    expect(await within(await bar()).findByRole("button", { name: "Merge into main" })).toBeEnabled();
    expect(within(await bar()).getByRole("button", { name: "Publish proof to Pages" })).toBeDisabled();
  });

  it("MGD-FR-LNQZ: Open diff shows the Changes panel in its branch mode against the base branch", async () => {
    renderTab();
    await bar();
    await userEvent.click(screen.getByRole("button", { name: "Open diff" }));
    await waitFor(() => expect(routes.openChanges).toHaveBeenCalled());
    expect(calls("save_changes_panel_state")).toEqual([{ state: { mode: "branch", textFilter: "x", targetBranch: "main" } }]);
  });
});

describe("the decision bar", () => {
  it("MGD-FR-EYSK, MGD-FR-DQNE, MGD-FR-BDLI: the question, one fact line, the publication choice, and the three actions", async () => {
    renderTab();
    const b = await bar();
    await waitFor(() => expect(b).toHaveTextContent("Merge Tokenize into main?"));
    await waitFor(() => expect(screen.getByTestId("mgd-facts")).toHaveTextContent("factory/t1 → main · 2 commits · review 1 of 1 ready · checks pass"));
    expect(within(b).getByRole("radio", { name: "Merge commit on main" })).toBeChecked();
    expect(within(b).getByRole("radio", { name: "Changes in base worktree" })).not.toBeChecked();
    for (const name of ["Publish proof to Pages", "Send back", "Merge into main"]) expect(within(b).getByRole("button", { name })).toBeInTheDocument();
  });

  it("MGD-FR-BDLI, MGD-FR-EZCM, MGD-FR-ANGW, MGD-FR-EAYS, MGD-FR-LFAV: the merge asks for the main branch, merges once with the chosen publication, and says what it wrote and unblocked", async () => {
    scriptedReads(mainGuard());
    renderTab();
    const b = await bar();
    await waitFor(() => expect(b).toHaveTextContent("into main?"));
    await userEvent.click(within(b).getByRole("radio", { name: "Changes in base worktree" }));
    await userEvent.click(within(b).getByRole("button", { name: "Merge into main" }));
    await waitFor(() => expect(currentMainBranchWrite()?.write).toBe("merge_factory_task"));
    expect(calls("merge_factory_task")).toEqual([]);
    act(() => settleMainBranchWrite(true));
    await waitFor(() => expect(calls("merge_factory_task")).toEqual([{ itemId: "t1", publication: "uncommitted" }]));
    expect(await screen.findByTestId("mgd-outcome")).toHaveTextContent("Merged into main. It unblocks T2.");
    expect(screen.queryByTestId("mgd-decision-bar")).toBeNull();
    expect(screen.getByTestId("proof-viewer")).toBeInTheDocument();
    expect(logInfo).toHaveBeenCalledWith(["frontend"], "factory task merge", { itemId: "t1", taskBranch: "factory/t1", base: "main", outcome: "merged" });
  });

  it("MGD-FR-MJJU: a conflict says that a merge run resolves it and the decision comes back to the inbox", async () => {
    mergeAnswer = () =>
      Promise.resolve({ result: "conflicted", mergeRunId: "m-1", writes: [{ repository: "", branch: "main", files: 2, state: "failed", reason: "conflict" }] });
    renderTab();
    await userEvent.click(await within(await bar()).findByRole("button", { name: "Merge into main" }));
    const out = await screen.findByTestId("mgd-outcome");
    expect(out).toHaveTextContent("A merge run resolves it in its own worktree");
    expect(out).toHaveTextContent("comes back to your inbox");
    await userEvent.click(within(out).getByRole("button", { name: "Show the merge run" }));
    expect(routes.openTab).toHaveBeenCalledWith({ kind: "run", runId: "m-1" }, "Run");
  });

  it("MGD-FR-MWJB: Send back asks first, says the branch stays, and starts a new run of the task", async () => {
    renderTab();
    const b = await bar();
    await userEvent.click(within(b).getByRole("button", { name: "Send back" }));
    const confirm = screen.getByTestId("mgd-send-back-confirm");
    expect(confirm).toHaveTextContent("The task branch stays, and a new run of the task starts.");
    expect(calls("start_factory_runs")).toEqual([]);
    await userEvent.click(within(confirm).getByRole("button", { name: "Send back" }));
    await waitFor(() => expect(calls("start_factory_runs")).toEqual([{ itemIds: ["t1"], hold: [] }]));
    expect(calls("merge_factory_task")).toEqual([]);
  });

  it("MGD-FR-MSOM: Publish proof to Pages publishes and shows the address", async () => {
    renderTab();
    const b = await bar();
    await waitFor(() => expect(within(b).getByRole("button", { name: "Publish proof to Pages" })).toBeEnabled());
    await userEvent.click(within(b).getByRole("button", { name: "Publish proof to Pages" }));
    expect(await screen.findByTestId("mgd-published")).toHaveTextContent("https://org.github.io/proofs/r-t1.html");
    expect(calls("publish_proof")).toEqual([{ runId: "r-t1" }]);
  });

  it("MGD-FR-YUGW, MBW-FR-OMDO: a later write that failed marks the rows and says what was written, with no revert", async () => {
    const writes: MergeWrite[] = [
      { repository: "vendor/kit", branch: "main", files: 3, state: "merged", reason: null },
      { repository: "", branch: "main", files: 1, state: "failed", reason: "The push was refused." },
    ];
    mergeAnswer = () => Promise.reject({ code: "merge_failed", message: "The merge stopped.", writes });
    renderTab();
    await userEvent.click(await within(await bar()).findByRole("button", { name: "Merge into main" }));
    const rows = await screen.findByTestId("mgd-writes");
    expect(within(rows).getByTestId("mgd-write-1")).toHaveTextContent("merged");
    expect(within(rows).getByTestId("mgd-write-2")).toHaveTextContent("failed");
    expect(within(rows).getByTestId("mgd-write-2")).toHaveTextContent("The push was refused.");
    expect(rows).toHaveTextContent("The merge wrote vendor/kit main and did not write this repository main. Nothing was reverted. A new merge writes only what is not merged.");
    expect(within(await bar()).queryByRole("button", { name: /revert/i })).toBeNull();
  });

  it("MGD-FR-XSUG, FOR-FR-UXLQ, MBW-FR-YSMC: a refusal that names two writes lists them with their state, asks for the branch of its guard, and the merged rows stay with the outcome", async () => {
    scriptedReads(mainGuard({ confirmed: true }));
    const writes = (state: MergeWrite["state"]): MergeWrite[] => [
      { repository: "vendor/kit", branch: "main", files: 3, state, reason: null },
      { repository: "", branch: "main", files: 1, state, reason: null },
    ];
    const answers = [
      () =>
        Promise.reject({
          code: "main_branch_write_unconfirmed",
          message: "The write to a main branch is not confirmed.",
          guard: mainGuard({ repository: "vendor/kit" }),
          writes: writes("pending"),
        }),
      () => Promise.resolve({ result: "merged", commit: "abc", writes: writes("merged") }),
    ];
    mergeAnswer = () => answers.shift()!();
    renderTab();
    await userEvent.click(await within(await bar()).findByRole("button", { name: "Merge into main" }));
    await waitFor(() => expect(currentMainBranchWrite()?.guard?.repository).toBe("vendor/kit"));
    const pending = within(await bar()).getByTestId("mgd-writes");
    expect(within(pending).getByTestId("mgd-write-1")).toHaveTextContent("Merge into vendor/kit main");
    expect(within(pending).getByTestId("mgd-write-1")).toHaveTextContent("3 files");
    expect(within(pending).getByTestId("mgd-write-1")).toHaveTextContent("pending");
    expect(within(pending).getByTestId("mgd-write-2")).toHaveTextContent("pending");
    act(() => settleMainBranchWrite(true));
    expect(await screen.findByTestId("mgd-outcome")).toHaveTextContent("Merged into main.");
    expect(screen.queryByTestId("mgd-decision-bar")).toBeNull();
    const done = screen.getByTestId("mgd-writes");
    expect(within(done).getByTestId("mgd-write-1")).toHaveTextContent("merged");
    expect(within(done).getByTestId("mgd-write-2")).toHaveTextContent("merged");
    expect(calls("merge_factory_task")).toHaveLength(2);
  });

  it("FOR-FR-CIIC: a refusal with one write and nothing written shows the refusal, and no partial failure", async () => {
    mergeAnswer = () =>
      Promise.reject({
        code: "stale_plan",
        message: "The plan changed.",
        writes: [{ repository: "", branch: "main", files: 1, state: "pending", reason: null }],
      });
    renderTab();
    await userEvent.click(await within(await bar()).findByRole("button", { name: "Merge into main" }));
    await waitFor(() => expect(visibleToasts()[0]).toMatchObject({ level: "Error", title: "Not merged" }));
    expect(screen.queryByTestId("mgd-failure")).toBeNull();
    expect(screen.queryByTestId("mgd-writes")).toBeNull();
  });

  it("MGD-FR-LVQK: a task merged in another surface closes the bar and says what happened", async () => {
    renderTab();
    await bar();
    state = { ...state, items: state.items.map((i) => (i.itemId === "t1" ? { ...i, status: "merged" as const } : i)) };
    emit("factory-changed", { revision: "rev-2" });
    expect(await screen.findByTestId("mgd-elsewhere")).toHaveTextContent("merged in another surface");
    expect(screen.queryByTestId("mgd-decision-bar")).toBeNull();
  });

  it("MGD-FR-MZKA: the tab hosts the discussion of the surface merge with the task as its subject", async () => {
    renderTab();
    await bar();
    await waitFor(() =>
      expect(calls("get_factory_discussion_context")[0]).toMatchObject({ target: { kind: "factory", surface: "merge", subject: "t1" } }),
    );
    expect(await screen.findByPlaceholderText("Ask about this merge")).toBeInTheDocument();
  });
});

describe("the base branch and the focus", () => {
  it("MGD-FR-EZCM: until the base branch is read, Merge and Open diff are off and nothing merges", async () => {
    compareAnswer = () => new Promise(() => {});
    renderTab();
    const b = await bar();
    expect(within(b).getByRole("button", { name: "Merge into the base branch" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Open diff" })).toBeDisabled();
    fireEvent.click(within(b).getByRole("button", { name: "Merge into the base branch" }));
    expect(calls("merge_factory_task")).toEqual([]);
    expect(routes.openChanges).not.toHaveBeenCalled();
  });

  it("MGD-FR-EZCM: a base branch that cannot be read shows the error, and the merge stays off", async () => {
    compareAnswer = () => Promise.reject({ code: "unknown_branch", message: "The branch is gone." });
    renderTab();
    expect(await screen.findByTestId("mgd-compare-error")).toHaveTextContent("The base branch could not be read. The branch is gone.");
    expect(within(await bar()).getByRole("button", { name: "Merge into the base branch" })).toBeDisabled();
  });

  it("MGD-FR-ANGW, MBW-FR-GYVD: a cancelled write confirmation gives the focus back to Merge", async () => {
    scriptedReads(mainGuard());
    renderTab();
    const b = await bar();
    const merge = await within(b).findByRole("button", { name: "Merge into main" });
    await waitFor(() => expect(merge).toBeEnabled());
    await userEvent.click(merge);
    await waitFor(() => expect(currentMainBranchWrite()?.write).toBe("merge_factory_task"));
    act(() => (document.activeElement as HTMLElement | null)?.blur());
    act(() => settleMainBranchWrite(false));
    await waitFor(() => expect(document.activeElement).toBe(within(screen.getByTestId("mgd-decision-bar")).getByRole("button", { name: "Merge into main" })));
    expect(calls("merge_factory_task")).toEqual([]);
  });
});

describe("after the merge", () => {
  it("MGD-FR-EAYS, MGD-FR-XSUG, FOR-FR-OANR: the write rows stay with the outcome after the task branch is removed", async () => {
    const writes: MergeWrite[] = [
      { repository: "vendor/kit", branch: "main", files: 3, state: "merged", reason: null },
      { repository: "", branch: "main", files: 1, state: "merged", reason: null },
    ];
    mergeAnswer = () => {
      // The merge records the item as merged and removes its task branch.
      state = { ...state, items: state.items.map((i) => (i.itemId === "t1" ? { ...i, status: "merged" as const, taskBranch: null } : i)) };
      return Promise.resolve({ result: "merged", commit: "abc", writes });
    };
    renderTab();
    const merge = await within(await bar()).findByRole("button", { name: "Merge into main" });
    await waitFor(() => expect(merge).toBeEnabled());
    await userEvent.click(merge);
    expect(await screen.findByTestId("mgd-outcome")).toHaveTextContent("Merged into main.");
    await waitFor(() => expect(calls("get_factory_state").length).toBeGreaterThan(1));
    const rows = await screen.findByTestId("mgd-writes");
    expect(within(rows).getByTestId("mgd-write-1")).toHaveTextContent("factory/t1 → vendor/kit/main");
    await waitFor(() => expect(document.activeElement).toBe(screen.getByTestId("mgd-outcome")));
  });
});

describe("the focus of a tab that opens", () => {
  it("TAB-FR-RHHY, INB-FR-NGPZ: a tab that opens while no control has the focus takes it at its root, past its loading line", async () => {
    (document.activeElement as HTMLElement | null)?.blur();
    renderTab();
    const tab = await screen.findByTestId("merge-tab");
    await waitFor(() => expect(document.activeElement).toBe(tab));
    expect(tab).toHaveAttribute("data-tab-root");
  });

  it("TAB-FR-RHHY: a control that has the focus keeps it when the tab opens", async () => {
    const control = document.createElement("button");
    document.body.appendChild(control);
    control.focus();
    try {
      renderTab();
      await screen.findByTestId("merge-tab");
      await bar();
      expect(document.activeElement).toBe(control);
    } finally {
      control.remove();
    }
  });
});

describe("the write rows", () => {
  it("MGD-FR-YUGW, GSM-FR-PQHS: a conflict in a submodule reads in words, and the line claims no merge run that the backend does not add", () => {
    render(
      <MergeWriteRows
        taskBranch="factory/t1"
        writes={[
          { repository: "vendor/a", branch: "main", files: 2, state: "merged", reason: null },
          { repository: "vendor/kit", branch: "main", files: 3, state: "failed", reason: "member_conflict: vendor/kit" },
          { repository: "", branch: "main", files: 1, state: "pending", reason: null },
        ]}
      />,
    );
    expect(screen.getByTestId("mgd-write-2")).toHaveTextContent("The merge into vendor/kit has a conflict. Settle it in vendor/kit, then merge again.");
    expect(screen.getByTestId("mgd-write-2")).not.toHaveTextContent("member_conflict");
    const rows = screen.getByTestId("mgd-writes");
    expect(rows).toHaveTextContent("Nothing was reverted.");
    expect(rows).not.toHaveTextContent("merge run");
  });

  it("MGD-FR-ZQXT: the line under several rows says an earlier write stays, and names no merge run", () => {
    render(
      <MergeWriteRows
        taskBranch="b"
        writes={[
          { repository: "vendor/kit", branch: "main", files: 3, state: "pending", reason: null },
          { repository: "", branch: "main", files: 1, state: "pending", reason: null },
        ]}
      />,
    );
    expect(screen.getByTestId("mgd-writes")).toHaveTextContent("If a later write fails, an earlier write stays merged.");
    expect(screen.getByTestId("mgd-writes")).not.toHaveTextContent("merge run");
  });

  it("MGD-FR-XSUG, MGD-FR-ZQXT: several writes list one row each in merge order, and the line says they are not atomic", () => {
    render(
      <MergeWriteRows
        taskBranch="factory/t1"
        writes={[
          { repository: "vendor/kit", branch: "main", files: 3, state: "pending", reason: null },
          { repository: "", branch: "main", files: null, state: "pending", reason: null },
        ]}
      />,
    );
    expect(screen.getByTestId("mgd-write-1")).toHaveTextContent("Merge into vendor/kit main");
    expect(screen.getByTestId("mgd-write-1")).toHaveTextContent("factory/t1 → vendor/kit/main · 3 files");
    expect(screen.getByTestId("mgd-write-2")).toHaveTextContent("factory/t1 → main");
    expect(screen.getByTestId("mgd-writes")).toHaveTextContent("The writes are not one atomic step.");
    cleanup();
    render(<MergeWriteRows taskBranch="b" writes={[{ repository: "", branch: "main", files: 1, state: "pending", reason: null }]} />);
    expect(screen.queryByTestId("mgd-writes")).toBeNull();
  });
});
