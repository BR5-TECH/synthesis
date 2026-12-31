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
import type { FactoryState, MergeState, FactoryTabTarget, RunPullRequest, RunPullRequestStatus } from "../../../types";
import { FactoryTabView } from "./FactoryTabView";
import { behaviorWords } from "./mgdModel";

const TARGET: FactoryTabTarget = { kind: "merge", itemId: "t1" };

const pr = (state: RunPullRequest["state"]): RunPullRequest => ({
  number: 7,
  url: "https://github.com/org/repo/pull/7",
  state,
  head: "factory/t1",
  base: "main",
  createdAt: "2026-01-01T00:00:00Z",
  stateCheckedAt: "2026-01-01T00:00:00Z",
});
const status = (state: RunPullRequest["state"] | null, prNote: RunPullRequestStatus["prNote"] = null): RunPullRequestStatus => ({
  targetBranch: "main",
  pullRequest: state ? pr(state) : null,
  prNote,
});

const GREEN: MergeState = { state: "green", head: "h1", reasons: [], rule: "ask" };
let mergeAnswer: () => Promise<unknown>;
let state: FactoryState;
let run: Record<string, unknown>;
let current: RunPullRequestStatus;
let refreshAnswer: () => Promise<unknown>;
let createAnswer: () => Promise<unknown>;
let proofAnswer: () => Promise<unknown>;
let sendBackAnswer: () => Promise<unknown>;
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
      item("f1", "feature", { hld: ["FA-1"], taskText: null, status: "waiting" }),
      item("t1", "task", { hld: ["FA-1"], status: "awaiting_merge", runs: ["r-t1"], taskBranch: "factory/t1", merge: GREEN }),
      item("t2", "task", { hld: ["FA-1"], status: "waiting", waitsOn: ["t1"] }),
    ],
    order: ["t1", "t2"],
  });
  run = {
    id: "r-t1",
    state: "completed",
    commits: ["c1", "c2"],
    observability: { passes: [{ pass: 1, status: "passed", verdict: "ready", findings: [] }] },
    proof: { state: "saved", draftId: "d1", size: 2048 },
  };
  current = status("open");
  refreshAnswer = () => Promise.resolve(current);
  proofAnswer = () =>
    Promise.resolve({
      html: "<html><head></head><body><a href='https://example.com/a'>a</a></body></html>",
      size: 2048,
      runId: "r-t1",
      runName: "Tokenize card numbers",
    });
  createAnswer = () => Promise.resolve(status("open"));
  sendBackAnswer = () => Promise.resolve({ runId: "r-2" });
  mergeAnswer = () => Promise.resolve(item("t1", "task", { status: "merged" }));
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
      case "get_run_pull_request":
        return Promise.resolve(structuredClone(current));
      case "refresh_run_pull_request":
        return refreshAnswer();
      case "create_run_pull_request":
        return createAnswer();
      case "read_proof":
        return proofAnswer();
      case "send_back_factory_item":
        return sendBackAnswer();
      case "merge_factory_item":
        return mergeAnswer();
      case "publish_proof":
        return Promise.resolve({ url: "https://org.github.io/proofs/r-t1.html" });
      case "restart_proof_step":
        return Promise.resolve(structuredClone(run));
      case "load_changes_panel_state":
        return Promise.resolve({ mode: "uncommitted", textFilter: "x" });
      case "save_changes_panel_state":
        return Promise.resolve();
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
const statement = async () => (await screen.findByTestId("mgd-statement")).textContent;

describe("the proof", () => {
  it("MGD-FR-CPMO, MGD-FR-JLTK: the label is Proof and the citation, the chip is DOC, and the header names the size", async () => {
    renderTab();
    await waitFor(() => expect(routes.relabel).toHaveBeenCalledWith(TARGET, "Proof · FA-1 T1"));
    expect(screen.getByTestId("mgd-chip")).toHaveTextContent("DOC");
    expect(await screen.findByTestId("mgd-proof-size")).toHaveTextContent("· 2.0 KB");
    expect(calls("read_proof")).toEqual([{ runId: "r-t1" }]);
  });

  it("MGD-FR-CPMO: the label of an ad-hoc item is its AH id", async () => {
    state = factoryState({
      items: [item("AH-2", "adhoc", { name: "Fix typo", status: "awaiting_merge", runs: ["r-t1"], taskBranch: "factory/ah2" })],
      order: ["AH-2"],
    });
    render(<FactoryTabView target={{ kind: "merge", itemId: "AH-2" }} />);
    await waitFor(() => expect(routes.relabel).toHaveBeenCalledWith({ kind: "merge", itemId: "AH-2" }, "Proof · AH-2"));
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

  it("MGD-FR-VQTP: a run with no proof says so and offers Make the proof again; the pull request bar stays", async () => {
    run.proof = { state: "missing", draftId: "d1", error: "file_missing" };
    renderTab();
    const missing = await screen.findByTestId("mgd-proof-missing");
    expect(missing).toHaveTextContent("proof of this run is missing");
    await userEvent.click(within(missing).getByRole("button", { name: "Make the proof again" }));
    await waitFor(() => expect(calls("restart_proof_step")).toEqual([{ runId: "r-t1" }]));
    expect(await within(await bar()).findByRole("button", { name: "Open pull request" })).toBeEnabled();
    expect(within(await bar()).getByRole("button", { name: "Publish proof to Pages" })).toBeDisabled();
  });

  it.each([
    { name: "no source task", proof: { state: "missing" as const, error: "file_missing" }, words: "records no source task" },
    { name: "no proof step", proof: { state: "off" as const }, words: "made no proof of delivery" },
    { name: "a replaced proof", proof: { state: "saved" as const, draftId: "d1", size: 10 }, words: "A later run replaced the proof." },
  ])("MGD-FR-VQTP: $name states why and offers no restart", async ({ proof, words }) => {
    run.proof = proof;
    proofAnswer = () => Promise.reject("proof_replaced");
    renderTab();
    expect(await screen.findByTestId("mgd-proof-none")).toHaveTextContent(words);
    expect(screen.queryByRole("button", { name: "Make the proof again" })).toBeNull();
    expect(within(await bar()).getByRole("button", { name: "Publish proof to Pages" })).toBeDisabled();
  });

  it("MGD-FR-LNQZ: Open diff shows the Commits panel in its branch mode against the target branch of the run", async () => {
    renderTab();
    await waitFor(() => expect(screen.getByRole("button", { name: "Open diff" })).toBeEnabled());
    await userEvent.click(screen.getByRole("button", { name: "Open diff" }));
    await waitFor(() => expect(routes.openChanges).toHaveBeenCalled());
    expect(calls("save_changes_panel_state")).toEqual([{ state: { mode: "branch", textFilter: "x", targetBranch: "main" } }]);
  });
});

describe("the pull request bar", () => {
  it("MGD-FR-EYSK, MGD-FR-IACG, MGD-FR-DQNE: an open pull request reads in words, with one fact line and the five actions", async () => {
    renderTab();
    const b = await bar();
    await waitFor(() => expect(b).toHaveTextContent("Pull request #7 is open"));
    await waitFor(() => expect(screen.getByTestId("mgd-facts")).toHaveTextContent("factory/t1 → main · 2 commits · review 1 of 1 ready · checks pass"));
    expect(calls("get_run_pull_request")).toEqual([{ runId: "r-t1" }]);
    for (const name of ["Publish proof to Pages", "Send back", "Read state now", "Open pull request", "Merge"]) {
      expect(within(b).getByRole("button", { name })).toBeEnabled();
    }
    // MGD-FR-LMLD: this run holds no behaviors.
    expect(screen.queryByTestId("mgd-behaviors")).toBeNull();
  });

  it("MGD-FR-LZFV, MGD-FR-LMLD: the bar states what the review found, the open list starts with what is not clear, and no action is off", async () => {
    run = {
      ...run,
      behaviors: [
        { behavior: "The panel says that nothing is queued", state: "confirmed" },
        { behavior: "The text is readable", state: "not_clear", note: "No test shows it." },
      ],
    };
    renderTab();
    const line = await screen.findByRole("button", { name: "1 of 2 behaviors confirmed, 1 not clear" });
    expect(screen.queryByRole("list", { name: "What the review found" })).toBeNull();
    fireEvent.click(line);
    const rows = within(screen.getByRole("list", { name: "What the review found" })).getAllByRole("listitem");
    expect(rows.map((r) => r.textContent)).toEqual([
      "The text is readablenot clear: No test shows it.",
      "The panel says that nothing is queuedconfirmed",
    ]);
    expect(screen.getByRole("button", { name: "Open pull request" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "Send back" })).toBeEnabled();
    expect(behaviorWords([{ behavior: "a", state: "confirmed" }, { behavior: "b", state: "confirmed" }])).toBe("2 behaviors confirmed");
  });

  it("MGD-FR-IACG, MGD-FR-VNKF: the number is a link, and Open pull request asks first and names the address", async () => {
    renderTab();
    const b = await bar();
    await userEvent.click(await within(b).findByRole("button", { name: "#7" }));
    expect(await screen.findByTestId("mgd-link-confirm")).toHaveTextContent("Open https://github.com/org/repo/pull/7 in the system browser?");
    expect(openUrl).not.toHaveBeenCalled();
    await userEvent.click(within(screen.getByTestId("mgd-link-confirm")).getByRole("button", { name: "Open" }));
    expect(openUrl).toHaveBeenCalledWith("https://github.com/org/repo/pull/7");
    await userEvent.click(within(b).getByRole("button", { name: "Open pull request" }));
    expect(await screen.findByTestId("mgd-link-confirm")).toHaveTextContent("pull/7");
  });

  it("MGD-FR-IACG: the bar reads the pull request again on a change of the run", async () => {
    renderTab();
    await waitFor(async () => expect(await statement()).toBe("Pull request #7 is open"));
    current = status("closed");
    emit("graduation-run-changed", { run_id: "r-t1", state: "completed" });
    await waitFor(async () => expect(await statement()).toBe("Pull request #7 is closed"));
  });

  it("MGD-FR-EYSK, MGD-FR-DQNE: a task with no pull request says so, and Open pull request is off with its reason", async () => {
    current = status(null);
    renderTab();
    const b = await bar();
    await waitFor(() => expect(b).toHaveTextContent("No pull request yet"));
    const open = within(b).getByRole("button", { name: "Open pull request" });
    expect(open).toBeDisabled();
    expect(open).toHaveAccessibleDescription("The task has no pull request yet.");
  });

  it("MGD-FR-MJJU: a run with a note shows the reason in words and Create pull request, which invokes create_run_pull_request", async () => {
    current = status(null, "not_github");
    renderTab();
    const note = await screen.findByTestId("mgd-note");
    expect(note).toHaveTextContent("The remote is not on GitHub. The branch is pushed. Open the pull request by hand.");
    await userEvent.click(within(note).getByRole("button", { name: "Create pull request" }));
    await waitFor(() => expect(calls("create_run_pull_request")).toEqual([{ runId: "r-t1" }]));
    await waitFor(async () => expect(await statement()).toBe("Pull request #7 is open"));
    expect(visibleToasts()[0]).toMatchObject({ level: "Info", title: "Pull request #7 is open" });
  });

  it.each([
    [
      "is refused",
      "no_token",
      () => Promise.reject({ code: "pull_request_not_applicable", message: "The run has no pull request end." }),
      "Add a token, then create the pull request.",
    ],
    [
      "ends with a note again",
      "github_app_failed",
      () => Promise.resolve(status(null, "github_app_failed")),
      "The GitHub App could not create the pull request. The branch is pushed. Check the App in Settings → GitHub and delivery → GitHub",
    ],
  ] as const)("MGD-FR-MJJU: a creation that %s shows an error toast and keeps the note", async (_name, note, answer, words) => {
    current = status(null, note);
    createAnswer = answer;
    renderTab();
    await userEvent.click(await screen.findByRole("button", { name: "Create pull request" }));
    await waitFor(() => expect(visibleToasts()[0]).toMatchObject({ level: "Error", title: "Pull request not created" }));
    expect(screen.getByTestId("mgd-note")).toHaveTextContent(words);
  });

  it("MGD-FR-EKHS: a pull request that closed says that it closed with no merge, and Create pull request is the primary action", async () => {
    current = status("closed");
    renderTab();
    const b = await bar();
    expect(await within(b).findByTestId("mgd-closed")).toHaveTextContent("It closed with no merge. The task branch stays.");
    expect(within(b).queryByRole("button", { name: /^Merge/ })).toBeNull();
    expect(within(b).getByRole("button", { name: "Create pull request" })).toHaveClass("btn--primary");
    await userEvent.click(within(b).getByRole("button", { name: "Create pull request" }));
    await waitFor(() => expect(calls("create_run_pull_request")).toHaveLength(1));
  });

  it("MGD-FR-EAYS: a pull request that merged names its target branch and what it unblocks, and the bar holds Open pull request and Publish proof alone", async () => {
    current = status("merged");
    state = { ...state, items: state.items.map((i) => (i.itemId === "t1" ? { ...i, status: "merged" as const, taskBranch: null } : i)) };
    renderTab();
    const b = await bar();
    expect(await within(b).findByTestId("mgd-merged")).toHaveTextContent("Merged on GitHub. It merged into main. It unblocks T2.");
    expect(within(b).getAllByRole("button").map((x) => x.textContent)).toEqual(["#7", "Publish proof to Pages", "Open pull request"]);
    expect(screen.queryByTestId("mgd-elsewhere")).toBeNull();
    expect(await screen.findByTestId("proof-viewer")).toBeInTheDocument();
  });

  const withMerge = (merge: MergeState) => {
    state = { ...state, items: state.items.map((i) => (i.itemId === "t1" ? { ...i, merge } : i)) };
  };

  it("MGD-FR-JGMO, MGD-FR-INYI: a green pull request merges on one click, for the head of the shown state", async () => {
    withMerge({ ...GREEN, rule: "when_green" });
    renderTab();
    expect(await screen.findByTestId("mgd-merge-state")).toHaveTextContent("Ready to merge · Merges when green");
    await userEvent.click(screen.getByRole("button", { name: "Merge" }));
    await waitFor(() => expect(calls("merge_factory_item")).toEqual([{ itemId: "t1", expectedHead: "h1", acceptReasons: [] }]));
    await waitFor(() => expect(visibleToasts()[0]).toMatchObject({ level: "Info", title: "Merged" }));
  });

  it("MGD-FR-HZNK: a pull request that is not green asks first, and sends the reasons that the author accepted", async () => {
    withMerge({
      state: "not_green",
      head: "h1",
      rule: "ask",
      reasons: [{ code: "no_checks", detail: null }, { code: "behavior_unclear", detail: "2" }],
    });
    renderTab();
    const lines = await screen.findByTestId("mgd-merge-state");
    expect(lines).toHaveTextContent("Needs you: the pull request has no check · Asks you");
    expect(within(lines).getAllByRole("listitem").map((l) => l.textContent)).toEqual(["2 behaviors are not clear"]);
    await userEvent.click(screen.getByRole("button", { name: "Merge anyway…" }));
    const ask = screen.getByTestId("mgd-confirm");
    expect(ask).toHaveTextContent("Merge it although the pull request has no check, and 2 behaviors are not clear?");
    expect(calls("merge_factory_item")).toHaveLength(0);
    // A held Enter answers nothing, and Escape goes back to the action.
    const yes = within(ask).getByRole("button", { name: "Merge anyway" });
    expect(yes).toHaveFocus();
    expect(fireEvent.keyDown(yes, { key: "Enter", repeat: true })).toBe(false);
    expect(fireEvent.keyDown(yes, { key: "Enter" })).toBe(true);
    await userEvent.keyboard("{Escape}");
    expect(screen.getByRole("button", { name: "Merge anyway…" })).toHaveFocus();
    await userEvent.click(screen.getByRole("button", { name: "Merge anyway…" }));
    await userEvent.click(within(screen.getByTestId("mgd-confirm")).getByRole("button", { name: "Merge anyway" }));
    await waitFor(() =>
      expect(calls("merge_factory_item")).toEqual([{ itemId: "t1", expectedHead: "h1", acceptReasons: ["no_checks", "behavior_unclear"] }]),
    );
  });

  it.each([
    ["checks_pending", "pending", "Waits for the checks to end", "Checks run"],
    ["blocked_by_github", "not_green", "Needs you: GitHub blocks the merge", "GitHub blocks the merge"],
  ] as const)("MGD-FR-HZNK: with %s the merge is off with its reason", async (code, color, line, why) => {
    withMerge({ state: color, head: "h1", rule: "ask", reasons: [{ code, detail: null }] });
    renderTab();
    expect(await screen.findByTestId("mgd-merge-state")).toHaveTextContent(line);
    expect(screen.getByTestId("mgd-merge")).toBeDisabled();
    expect(screen.getByTestId("mgd-merge")).toHaveAttribute("title", why);
  });

  it.each([
    [{ code: "head_moved", message: "head_moved" }, "Not merged. New commits arrived. Look at the pull request again."],
    [{ code: "merge_refused", message: "merge_refused: A review is required" }, "GitHub refused the merge: A review is required"],
  ])("MGD-FR-AZOQ: a refused merge says why and reads the state again", async (error, words) => {
    mergeAnswer = () => Promise.reject(error);
    renderTab();
    await screen.findByTestId("mgd-merge-state");
    const before = calls("get_factory_state").length;
    await userEvent.click(screen.getByRole("button", { name: "Merge" }));
    expect(await screen.findByTestId("mgd-merge-refusal")).toHaveTextContent(words);
    await waitFor(() => expect(calls("get_factory_state").length).toBeGreaterThan(before));
  });

  it("MGD-FR-ANGW, MGD-FR-LFAV: Read state now invokes refresh_run_pull_request and shows the state that it returns", async () => {
    renderTab();
    await waitFor(async () => expect(await statement()).toBe("Pull request #7 is open"));
    refreshAnswer = () => Promise.resolve(status("merged"));
    await userEvent.click(within(await bar()).getByRole("button", { name: "Read state now" }));
    await waitFor(async () => expect(await statement()).toBe("Pull request #7 is merged"));
    expect(calls("refresh_run_pull_request")).toEqual([{ runId: "r-t1" }]);
    expect(logInfo).toHaveBeenCalledWith(["frontend"], "pull request state read", { itemId: "t1", taskBranch: "factory/t1", base: "main", outcome: "merged" });
  });

  it("MGD-FR-ANGW: a read that fails keeps the last state and says so in words", async () => {
    renderTab();
    await waitFor(async () => expect(await statement()).toBe("Pull request #7 is open"));
    refreshAnswer = () => Promise.reject({ code: "github_unreachable", message: "GitHub did not answer." });
    await userEvent.click(within(await bar()).getByRole("button", { name: "Read state now" }));
    expect(await screen.findByTestId("mgd-read-failed")).toHaveTextContent("The state could not be read. The last state stays.");
    expect(await statement()).toBe("Pull request #7 is open");
  });

  it("MGD-FR-MWJB, MGD-FR-QHTL: Send back asks what is wrong and starts a run with the text; a refusal keeps the text, and Cancel starts nothing", async () => {
    renderTab();
    const b = await bar();
    const open = async () => {
      await userEvent.click(await within(b).findByRole("button", { name: "Send back" }));
      return screen.getByTestId("mgd-send-back-form");
    };
    let form = await open();
    expect(within(form).getByLabelText("What is wrong?")).toHaveFocus();
    expect(form).toHaveTextContent("The task branch stays. A new run corrects the work with this text.");
    await userEvent.type(within(form).getByLabelText("What is wrong?"), "  ");
    expect(within(form).getByRole("button", { name: "Send back" })).toBeDisabled();
    await userEvent.click(within(form).getByRole("button", { name: "Cancel" }));
    expect(within(b).getByRole("button", { name: "Send back" })).toHaveFocus();
    expect(calls("send_back_factory_item")).toEqual([]);

    form = await open();
    sendBackAnswer = () => Promise.reject({ code: "vendor_image_unconfigured", message: "vendor_image_unconfigured" });
    await userEvent.type(within(form).getByLabelText("What is wrong?"), "The label is wrong. ");
    await userEvent.click(within(form).getByRole("button", { name: "Send back" }));
    await waitFor(() => expect(within(form).getByRole("button", { name: "Send back" })).toBeEnabled());
    expect(within(form).getByLabelText("What is wrong?")).toHaveValue("The label is wrong. ");
    await waitFor(() => expect(within(form).getByLabelText("What is wrong?")).toHaveFocus());
    expect(visibleToasts()[0]).toMatchObject({
      level: "Error",
      title: "Not sent back",
      body: "This project has no agent image configured for the active agent.",
    });
    sendBackAnswer = () => Promise.resolve({ runId: "r-2" });
    await userEvent.click(within(form).getByRole("button", { name: "Send back" }));
    await waitFor(() => expect(screen.queryByTestId("mgd-send-back-form")).toBeNull());
    const sent = { itemId: "t1", instruction: "The label is wrong." };
    expect(calls("send_back_factory_item")).toEqual([sent, sent]);
  });

  it("MGD-FR-MSOM: Publish proof to Pages publishes and shows the address", async () => {
    renderTab();
    const b = await bar();
    await waitFor(() => expect(within(b).getByRole("button", { name: "Publish proof to Pages" })).toBeEnabled());
    await userEvent.click(within(b).getByRole("button", { name: "Publish proof to Pages" }));
    expect(await screen.findByTestId("mgd-published")).toHaveTextContent("https://org.github.io/proofs/r-t1.html");
    expect(calls("publish_proof")).toEqual([{ runId: "r-t1" }]);
  });

  it("MGD-FR-MSOM, MBW-FR-GYVD: a cancelled write confirmation of the publication leaves the focus in the bar", async () => {
    scriptedReads(mainGuard());
    publishRefusal();
    renderTab();
    const b = await bar();
    await waitFor(() => expect(within(b).getByRole("button", { name: "Publish proof to Pages" })).toBeEnabled());
    await userEvent.click(within(b).getByRole("button", { name: "Publish proof to Pages" }));
    await waitFor(() => expect(currentMainBranchWrite()?.write).toBe("publish_proof"));
    act(() => (document.activeElement as HTMLElement | null)?.blur());
    act(() => settleMainBranchWrite(false));
    await waitFor(() => expect(screen.getByTestId("mgd-decision-bar")).toContainElement(document.activeElement as HTMLElement));
  });

  it("MGD-FR-LVQK: a task that was sent back in another surface closes the bar and says what happened", async () => {
    renderTab();
    await bar();
    state = { ...state, items: state.items.map((i) => (i.itemId === "t1" ? { ...i, status: "running" as const } : i)) };
    emit("factory-changed", { revision: "rev-2" });
    expect(await screen.findByTestId("mgd-elsewhere")).toHaveTextContent("The task was sent back");
    expect(screen.queryByTestId("mgd-decision-bar")).toBeNull();
  });

  it("MGD-FR-MZKA, FFL-FR-AUNT: the tab hosts the discussion of the surface merge, and the composer asks about this pull request", async () => {
    renderTab();
    await bar();
    await waitFor(() =>
      expect(calls("open_factory_discussion")[0]).toEqual({ target: { kind: "factory", surface: "merge", subject: "t1" } }),
    );
    expect(await screen.findByPlaceholderText("Ask about this pull request")).toBeInTheDocument();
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

/** The publication asks for the Pages branch, so a write confirmation opens. */
function publishRefusal() {
  const base = invokeMock.getMockImplementation()!;
  invokeMock.mockImplementation((cmd: string, ...rest: unknown[]) =>
    cmd === "publish_proof"
      ? Promise.reject({
          code: "main_branch_write_unconfirmed",
          message: "The write to a main branch is not confirmed.",
          guard: mainGuard({ branch: "gh-pages" }),
        })
      : base(cmd, ...rest),
  );
}
