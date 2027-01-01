/**
 * The Reconcile tab (`RCT-reconcile-tab.md`).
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
const logInfo = vi.fn();
vi.mock("../../../logging", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../../logging")>();
  return { ...actual, logInfo: (...args: Parameters<typeof actual.logInfo>) => (logInfo(...args), actual.logInfo(...args)) };
});

import { resetLogBufferForTest } from "../../../logging";
import { publishProjectAgents, resetAgentRegistry } from "../../../state/agentRegistry";
import { resetDiscussionColumns } from "../../../state/discussionColumn";
import { configureFactoryShell, resetFactoryTabsForTest, type FactoryShellRoutes } from "../../../state/factoryTabs";
import { resetPromptProposals } from "../../../state/promptProposals";
import { resetToasts } from "../../../state/toasts";
import { placesOf, TASK } from "../../../test/editDestinationFixtures";
import { projectAgent } from "../../../test/editorAgentsFixtures";
import { factoryState, item, PLAN_DOC } from "../../../test/factoryFixtures";
import type { FactoryState, ReconcileFinding } from "../../../types";
import { FactoryTabView } from "./FactoryTabView";

const HLD = "# HLD\n\n## Factory\n\n- **FA-16 State.** The orchestrator keeps its state on disk.\n- old line\n";
const AT = "2026-12-20T09:00:00Z";

const finding = (id: string, kind: ReconcileFinding["kind"], over: Partial<ReconcileFinding> = {}): ReconcileFinding => ({
  id,
  kind,
  featureId: null,
  itemIds: ["t1"],
  evidence: { commits: ["abcdef1234"], runId: "r-t1", hasProof: true, answers: [{ question: "Disk or memory?", answer: "Disk", pass: 1 }] },
  proposalRef: null,
  mergedAt: AT,
  ...over,
});

let findings: ReconcileFinding[];
let inSync = 0;
let state: FactoryState;
let routes: { [K in keyof FactoryShellRoutes]: ReturnType<typeof vi.fn> };
let proposal: Record<string, unknown>;

const calls = (cmd: string) => invokeMock.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1] as Record<string, unknown>);

function emit(name: string, payload: unknown = {}) {
  act(() => (listeners[name] ?? []).forEach((h) => h({ payload })));
}

beforeEach(() => {
  resetLogBufferForTest();
  resetAgentRegistry();
  resetDiscussionColumns();
  resetFactoryTabsForTest();
  resetPromptProposals();
  resetToasts();
  logInfo.mockClear();
  state = factoryState({
    // HLI-FR-EKPW: the HLD alone names t2, so it has no link line.
    items: [
      item("t1", "task", { hld: ["FA-16"], status: "merged" }),
      item("t2", "task", { hld: [], linked: ["FA-16"], status: "waiting" }),
    ],
    order: ["t1", "t2"],
    roles: { planning: null, floor: null, reconcile: "a9", architecture: null },
  });
  findings = [
    finding("h1", "hld_hunk", { featureId: "FA-16", proposalRef: { proposalId: "pp1", path: "docs/HLD.md" } }),
    finding("o1", "off_hld", { itemIds: ["t2"] }),
    finding("s1", "changed_since_planned", { featureId: "FA-7", itemIds: ["t1", "t2"] }),
  ];
  inSync = 0;
  proposal = {
    id: "pp1",
    artifactId: "docs/HLD.md",
    path: "docs/HLD.md",
    agent: { kind: "agent", agentId: "a9", handle: "keeper" },
    rationale: "The run answered that the state lives on disk, so the HLD must say so.",
    threadId: "rc-1",
    commentId: "c1",
    state: "pending",
    legacy: false,
    hunkCount: 1,
    counts: { pending: 1, discussing: 0, accepted: 0, rejected: 0, withdrawn: 0 },
    ledger: [{ id: "hk1", kind: "replace", state: "pending", edited: false, revision: 1 }],
    candidateEdited: false,
    commentOwed: false,
    createdAt: AT,
  };
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string, args: Record<string, unknown> = {}) => {
    switch (cmd) {
      case "append_log_records":
        return Promise.resolve();
      case "list_reconcile_findings":
        return Promise.resolve({ findings: structuredClone(findings), inSync });
      case "dismiss_reconcile_finding":
        findings = findings.filter((f) => f.id !== args.id);
        return Promise.resolve(structuredClone(findings));
      case "start_reconcile":
        return Promise.resolve({ started: true });
      case "get_factory_state":
        return Promise.resolve(structuredClone(state));
      case "get_delivery_source":
        return Promise.resolve({ kind: "file", flowId: "plan.flow.md", path: "plan.flow.md" });
      case "load_artifact_contents_by_id":
        return Promise.resolve({ body: args.id === "docs/HLD.md" ? HLD : JSON.stringify(PLAN_DOC), checksum: "c" });
      case "load_hld_index":
        return Promise.resolve({
          files: [{ path: "docs/HLD.md", component: null, missing: false, parts: [{ key: "FA-16", kind: "requirement", requirementId: "FA-16", title: "State", section: "Factory", line: 5, level: null, textHash: "h", tickets: [] }] }],
          duplicates: [],
          legacyIds: false,
        });
      case "list_prompt_change_proposals":
        return Promise.resolve([structuredClone(proposal)]);
      case "load_prompt_change_proposal_hunks":
        return Promise.resolve({
          hunks: [{ id: "hk1", kind: "replace", revision: 1, before: "old line", after: "new line", anchor: { lead: "", trail: "", hint_start: 0, hint_end: 0 } }],
          resolutions: [{ kind: "resolved", start: HLD.indexOf("old line"), end: HLD.indexOf("old line") + 8 }],
          checksum: "k",
          legacy: false,
        });
      case "accept_prompt_change_hunk":
      case "reject_prompt_change_hunk":
        return Promise.resolve({ proposal: { ...structuredClone(proposal), state: "accepted" }, resolved: false, originKind: "artifact_discussion" });
      case "get_edit_destinations":
        return Promise.resolve(placesOf(TASK));
      case "set_prompt_change_hunk_discussing":
        return Promise.resolve(structuredClone(proposal));
      case "list_project_agents":
        return Promise.resolve([projectAgent("keeper", "a9")]);
      case "list_discussions":
      case "list_agent_turns":
        return Promise.resolve([]);
      default:
        return Promise.reject(new Error(`unexpected ${cmd}`));
    }
  });
  routes = { openTab: vi.fn(), relabel: vi.fn(), close: vi.fn(), openFile: vi.fn(), openRun: vi.fn(), openRuns: vi.fn(), showPlanItem: vi.fn() };
  configureFactoryShell(routes as unknown as FactoryShellRoutes);
});
afterEach(cleanup);

const renderTab = () => render(<FactoryTabView target={{ kind: "reconcile" }} />);
const row = (id: string) => screen.findByTestId(`rct-finding-${id}`);

describe("the findings rail", () => {
  it("RCT-FR-NDQZ, RCT-FR-IUFN, RCT-FR-UKBL: the chip is HLD; the rail reads the findings and lists each with its badge, its reference, and a summary", async () => {
    renderTab();
    expect(screen.getByTestId("rct-chip")).toHaveTextContent("HLD");
    expect(await row("h1")).toHaveTextContent("HLD editFA-16");
    expect(await row("o1")).toHaveTextContent("off-HLD");
    expect(await row("s1")).toHaveTextContent("staleFA-7");
    expect(calls("list_reconcile_findings")).toHaveLength(1);
    emit("reconcile-findings-changed", { open: 3, running: false });
    await waitFor(() => expect(calls("list_reconcile_findings")).toHaveLength(2));
  });

  it("RCT-FR-GQJW: the header counts the merges, and the line under the rail names the agent and says it only proposes", async () => {
    publishProjectAgents([projectAgent("keeper", "a9")]);
    renderTab();
    await row("h1");
    expect(screen.getByTestId("rct-rail")).toHaveTextContent("Reconcile · after 2 merges");
    await waitFor(() => expect(screen.getByTestId("rct-agent-line")).toHaveTextContent("@keeper reads the HLD, the plan, the merged changes, and the run records. It only proposes."));
  });

  it("RCT-FR-CEXK, RCT-FR-KJIH: Reconcile now starts a pass and logs it; a running pass shows a live dot and reconciling", async () => {
    renderTab();
    await row("h1");
    await userEvent.click(screen.getByTestId("rct-start"));
    await waitFor(() => expect(calls("start_reconcile")).toHaveLength(1));
    expect(logInfo).toHaveBeenCalledWith(["frontend"], "reconcile started", { started: true });
    expect(await screen.findByTestId("rct-running")).toHaveTextContent("reconciling");
    emit("reconcile-findings-changed", { open: 4, running: false });
    await waitFor(() => expect(screen.queryByTestId("rct-running")).toBeNull());
  });

  it("RCT-FR-SCBB: an empty rail says the HLD and the work agree, and offers Reconcile now", async () => {
    findings = [];
    renderTab();
    const empty = await screen.findByTestId("rct-empty");
    expect(empty).toHaveTextContent("The HLD and the delivered work agree.");
    await userEvent.click(within(empty).getByRole("button", { name: "Reconcile now" }));
    await waitFor(() => expect(calls("start_reconcile")).toHaveLength(1));
  });
});

describe("an HLD hunk", () => {
  it("RCT-FR-HZEN, RCT-FR-YCKS: the detail names the feature and the run, gives the agent's sentence, and renders the hunk with its line numbers", async () => {
    renderTab();
    const detail = await screen.findByTestId("rct-detail");
    expect(detail).toHaveTextContent("HLD change for FA-16");
    expect(detail).toHaveTextContent("from run T1");
    expect(await within(detail).findByText("The run answered that the state lives on disk, so the HLD must say so.")).toBeInTheDocument();
    const hunk = screen.getByTestId("rct-hunk");
    await waitFor(() => expect(hunk).toHaveTextContent("docs/HLD.md › Factory › FA-16"));
    const lines = hunk.querySelectorAll(".fac-rct__line");
    expect([...lines].map((l) => l.getAttribute("data-sign"))).toEqual(["-", "+"]);
    expect(lines[0]).toHaveTextContent("6−old line");
    expect(lines[1]).toHaveTextContent("6+new line");
  });

  it("RCT-FR-CLEH, RCT-FR-VAAP: Accept edit and the A key accept through the prompt change review; R rejects", async () => {
    renderTab();
    const detail = await screen.findByTestId("rct-detail");
    expect(await within(detail).findByTestId("edit-destination")).toHaveTextContent("Goes to the branch of Card form");
    await waitFor(() => expect(within(detail).getByRole("button", { name: "Accept edit" })).toBeEnabled());
    await userEvent.click(within(detail).getByRole("button", { name: "Accept edit" }));
    await waitFor(() => expect(calls("accept_prompt_change_hunk")).toEqual([{ proposalId: "pp1", hunkId: "hk1", feedback: null, destination: TASK.destination }]));
    fireEvent.keyDown(screen.getByTestId("rct-list"), { key: "r" });
    await waitFor(() => expect(calls("reject_prompt_change_hunk")).toEqual([{ proposalId: "pp1", hunkId: "hk1", feedback: null }]));
  });

  it("RCT-FR-VAAP: J and K move through the rail; a key in a text field is the field's", async () => {
    renderTab();
    await waitFor(async () => expect(await row("h1")).toHaveAttribute("aria-selected", "true"));
    const tab = screen.getByTestId("rct-list");
    fireEvent.keyDown(tab, { key: "j" });
    await waitFor(() => expect(screen.getByTestId("rct-finding-o1")).toHaveAttribute("aria-selected", "true"));
    fireEvent.keyDown(tab, { key: "k" });
    await waitFor(() => expect(screen.getByTestId("rct-finding-h1")).toHaveAttribute("aria-selected", "true"));
    const field = document.createElement("textarea");
    screen.getByTestId("rct-rail").appendChild(field);
    fireEvent.keyDown(field, { key: "j" });
    expect(screen.getByTestId("rct-finding-h1")).toHaveAttribute("aria-selected", "true");
  });

  it("RCT-FR-QNMB: Discuss opens the composer of a new hunk discussion in the docked column", async () => {
    renderTab();
    const detail = await screen.findByTestId("rct-detail");
    await waitFor(() => expect(within(detail).getByRole("button", { name: "Discuss" })).toBeEnabled());
    await userEvent.click(within(detail).getByRole("button", { name: "Discuss" }));
    expect(await within(screen.getByTestId("rct-discussion")).findByText(/discussion about edit 1 of 1/)).toBeInTheDocument();
  });

  it("RCT-FR-PHBP, RCT-FR-EOIB: the evidence opens the proof and the run; the effect names the items that cite the feature", async () => {
    renderTab();
    const evidence = await screen.findByTestId("rct-evidence");
    expect(evidence).toHaveTextContent("abcdef1");
    expect(evidence).toHaveTextContent("Pass 1: Disk or memory? — Disk");
    await userEvent.click(within(evidence).getByRole("button", { name: "Proof of delivery" }));
    expect(routes.openTab).toHaveBeenCalledWith({ kind: "merge", itemId: "t1" }, "Merge");
    await userEvent.click(within(evidence).getByRole("button", { name: /^Run/ }));
    expect(routes.openTab).toHaveBeenCalledWith({ kind: "run", runId: "r-t1" }, "Run");
    await waitFor(() => expect(screen.getByTestId("rct-effect")).toHaveTextContent("T1, T2 link this part. An accept changes no approval and no scope."));
  });
});

describe("the keys and the guards", () => {
  /** Answer one command from the test, and every other one as the base mock does. */
  const answer = (name: string, reply: (args: Record<string, unknown>) => Promise<unknown>) => {
    const base = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation((cmd: string, args: Record<string, unknown> = {}) => (cmd === name ? reply(args) : base(cmd, args)));
  };
  const hunkShown = () => waitFor(() => expect(screen.getByTestId("rct-hunk").querySelectorAll(".fac-rct__line")).toHaveLength(2));

  it("RCT-FR-VAAP, RCT-FR-UKBL: the rail is one list box that takes the focus; the selected row is its active descendant", async () => {
    renderTab();
    await waitFor(async () => expect(await row("h1")).toHaveAttribute("aria-selected", "true"));
    const list = screen.getByTestId("rct-list");
    expect(list).toHaveAttribute("tabindex", "0");
    expect(list).toHaveAttribute("aria-activedescendant", (await row("h1")).id);
    list.focus();
    fireEvent.keyDown(list, { key: "j" });
    await waitFor(() => expect(list).toHaveAttribute("aria-activedescendant", screen.getByTestId("rct-finding-o1").id));
    expect(document.activeElement).toBe(list);
  });

  it("RCT-FR-VAAP: a key in the docked discussion column is not a key of the rail", async () => {
    renderTab();
    await waitFor(async () => expect(await row("h1")).toHaveAttribute("aria-selected", "true"));
    await hunkShown();
    fireEvent.keyDown(screen.getByTestId("rct-discussion"), { key: "j" });
    fireEvent.keyDown(screen.getByTestId("rct-discussion"), { key: "a" });
    expect(screen.getByTestId("rct-finding-h1")).toHaveAttribute("aria-selected", "true");
    expect(calls("accept_prompt_change_hunk")).toEqual([]);
  });

  it("RCT-FR-VAAP, RCT-FR-CLEH: A, R and the buttons do nothing on a hunk that is decided", async () => {
    proposal.ledger = [{ id: "hk1", kind: "replace", state: "accepted", edited: false, revision: 1 }];
    renderTab();
    await hunkShown();
    const detail = screen.getByTestId("rct-detail");
    await waitFor(() => expect(within(detail).getByRole("button", { name: "Accept edit" })).toBeDisabled());
    expect(within(detail).getByRole("button", { name: "Reject" })).toBeDisabled();
    fireEvent.keyDown(screen.getByTestId("rct-list"), { key: "a" });
    fireEvent.keyDown(screen.getByTestId("rct-doc"), { key: "r" });
    expect(calls("accept_prompt_change_hunk")).toEqual([]);
    expect(calls("reject_prompt_change_hunk")).toEqual([]);
  });

  it("RCT-FR-VAAP, PCR-FR-15: while the comment of an accept is owed, A and R send no second decision", async () => {
    answer("accept_prompt_change_hunk", () => Promise.reject(new Error("acceptance_incomplete: the comment is owed")));
    renderTab();
    await hunkShown();
    const detail = screen.getByTestId("rct-detail");
    await waitFor(() => expect(within(detail).getByRole("button", { name: "Accept edit" })).toBeEnabled());
    await userEvent.click(within(detail).getByRole("button", { name: "Accept edit" }));
    expect(await within(detail).findByRole("button", { name: "Retry" })).toBeInTheDocument();
    fireEvent.keyDown(screen.getByTestId("rct-list"), { key: "a" });
    fireEvent.keyDown(screen.getByTestId("rct-list"), { key: "r" });
    expect(calls("accept_prompt_change_hunk")).toHaveLength(1);
    expect(calls("reject_prompt_change_hunk")).toEqual([]);
  });

  it("RCT-FR-RWLK: Add to HLD… posts one request at a time; it is on again when the post settles", async () => {
    let settle: () => void = () => {};
    const held = () => new Promise<never>((_, reject) => (settle = () => reject(new Error("closed"))));
    answer("open_discussion", held);
    renderTab();
    await userEvent.click(await row("o1"));
    const add = within(screen.getByTestId("rct-detail")).getByRole("button", { name: "Add to HLD…" });
    await userEvent.click(add);
    await waitFor(() => expect(calls("open_discussion")).toHaveLength(1));
    expect(add).toBeDisabled();
    fireEvent.click(add);
    expect(calls("open_discussion")).toHaveLength(1);
    act(() => settle());
    await waitFor(() => expect(add).toBeEnabled());
    await userEvent.click(add);
    await waitFor(() => expect(calls("open_discussion")).toHaveLength(2));
  });
});

describe("the other findings", () => {
  it("RCT-FR-NPAW, RCT-FR-RWLK: an off-HLD item offers Add to HLD…, which posts a request to the agent and writes no HLD", async () => {
    renderTab();
    await userEvent.click(await row("o1"));
    const detail = screen.getByTestId("rct-detail");
    expect(detail).toHaveTextContent("was built with no HLD part");
    invokeMock.mockClear();
    await userEvent.click(within(detail).getByRole("button", { name: "Add to HLD…" }));
    await waitFor(() => expect(calls("open_discussion").length + calls("add_comment").length).toBeGreaterThan(0));
    const posted = [...calls("open_discussion"), ...calls("add_comment")][0];
    expect(String(posted.body)).toMatch(/built with no HLD part\. Propose a change to the HLD file/);
    expect(posted.selection).toEqual({ findingId: "o1" });
    expect(calls("accept_prompt_change_hunk")).toEqual([]);
  });

  it("RCT-FR-QDRB, RCT-FR-KJIH: Keep off-HLD dismisses the finding and logs its id", async () => {
    renderTab();
    await userEvent.click(await row("o1"));
    await userEvent.click(within(screen.getByTestId("rct-detail")).getByRole("button", { name: "Keep off-HLD" }));
    await waitFor(() => expect(calls("dismiss_reconcile_finding")).toEqual([{ id: "o1" }]));
    expect(logInfo).toHaveBeenCalledWith(["frontend"], "reconcile finding dismissed", { findingId: "o1", kind: "off_hld" });
    await waitFor(() => expect(screen.queryByTestId("rct-finding-o1")).toBeNull());
  });

  it("RCT-FR-HLIO: a stale finding lists its items, each with Open, and offers Dismiss", async () => {
    renderTab();
    await userEvent.click(await row("s1"));
    const detail = screen.getByTestId("rct-detail");
    const opens = within(detail).getAllByRole("button", { name: "Open" });
    expect(opens).toHaveLength(2);
    await userEvent.click(within(detail).getByRole("button", { name: "Dismiss" }));
    await waitFor(() => expect(calls("dismiss_reconcile_finding")).toEqual([{ id: "s1" }]));
  });

  it("RCT-FR-IMHM: the items in sync make no row; the rail states their count, and nothing where it is zero", async () => {
    const { unmount } = renderTab();
    await row("h1");
    expect(screen.queryByTestId("rct-in-sync")).toBeNull();
    unmount();
    inSync = 3;
    findings = [];
    renderTab();
    expect(await screen.findByTestId("rct-in-sync")).toHaveTextContent("3 in sync");
    expect(screen.getByTestId("rct-empty")).toBeInTheDocument();
  });

  it("RCT-FR-WHAH: the tab hosts the discussion of the surface reconcile, and the selected finding is the subject of the next message", async () => {
    renderTab();
    await row("h1");
    await waitFor(() =>
      expect(calls("open_factory_discussion")[0]).toEqual({ target: { kind: "factory", surface: "reconcile", subject: null } }),
    );
    expect(await screen.findByTestId("composer-subject")).toHaveTextContent("Finding");
    const first = screen.getByTestId("composer-subject").textContent;
    await userEvent.click(await row("s1"));
    await waitFor(() => expect(screen.getByTestId("composer-subject").textContent).not.toBe(first));
  });
});
