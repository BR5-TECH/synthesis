/** The Go window (`BTD-batch-decision.md`). */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invokeMock(...args) }));
const listeners: Record<string, ((event: { payload: unknown }) => void)[]> = {};
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, handler: (event: { payload: unknown }) => void) => {
    (listeners[name] ??= []).push(handler);
    return () => {
      listeners[name] = listeners[name].filter((h) => h !== handler);
    };
  }),
}));

import { resetLogBufferForTest } from "../../logging";
import { batchDecisionRequest, openGo, resetBatchDecisionForTest, type GoRequest } from "../../state/batchDecision";
import { resetToasts, visibleToasts } from "../../state/toasts";
import { factoryState, item, PLAN_DOC } from "../../test/factoryFixtures";
import { proposal, taskRow, withRow } from "../../test/mapPlanFixtures";
import type { FactoryState, GoAnswer, GoPreview, MapPlanProposal, MapPlanRow } from "../../types";
import { changesIn } from "./goChanges";
import { BatchDecisionHost } from "./BatchDecision";

let state: FactoryState;
let preview: GoPreview;
let answer: () => Promise<GoAnswer>;
const calls = (cmd: string) => invokeMock.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1] as Record<string, unknown>);

beforeEach(() => {
  resetLogBufferForTest();
  resetBatchDecisionForTest();
  resetToasts();
  state = factoryState({
    items: [
      item("f1", "feature", { hld: ["FA-5"], approval: "proposed", taskText: null, status: "not_approved" }),
      item("t1", "task", { status: "ready" }),
    ],
    order: ["t1"],
    mergeRule: { project: "ask", features: [] },
  });
  preview = {
    scope: { kind: "feature", itemId: "f1" },
    planRevision: "rev-1",
    seen: ["f1", "t1", "d1", "d2"].map((id) => ({ id, fingerprint: `${id}-1` })),
    approves: ["f1", "d1", "d2"],
    creates: [
      { id: "d1", taskId: "d1", name: "Store the card", featureId: "f1", after: [] },
      { id: "d2", taskId: "d2", name: "Show the card", featureId: "f1", after: ["d1"] },
    ],
    startsNow: ["t1", "d1"],
    waits: [{ id: "d2", on: [{ kind: "item", id: "d1", label: "Store the card" }] }],
    leftOut: [{ id: "x1", reason: "shelved" }],
    overlaps: [],
    mergeRule: "ask",
    levelBefore: "step",
  };
  answer = () => Promise.resolve({ complete: true, step: null, error: null, statusError: null, state });
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) => {
    switch (cmd) {
      case "append_log_records":
        return Promise.resolve();
      case "get_factory_state":
        return Promise.resolve(structuredClone(state));
      case "get_delivery_source":
        return Promise.resolve({ kind: "file", flowId: "p", path: "p" });
      case "load_artifact_contents_by_id":
        return Promise.resolve({ body: JSON.stringify(PLAN_DOC), checksum: "c" });
      case "preview_factory_go":
        return Promise.resolve(structuredClone(preview));
      case "go_factory":
        return answer();
      case "open_task":
        return Promise.resolve({ id: "d1", name: "Store the card", promptPath: "p.md" });
      case "load_task_file_contents":
        return Promise.resolve({ body: "The card is stored.", checksum: "c" });
      case "set_factory_merge_rule":
        return Promise.resolve(structuredClone(state));
      case "start_factory_runs":
        return Promise.resolve({ started: ["t1"], held: [], refused: [] });
      default:
        return Promise.reject(new Error(`unexpected ${cmd}`));
    }
  });
});
afterEach(cleanup);

const FEATURE: GoRequest = { scope: { kind: "feature", itemId: "f1" }, name: "Card capture" };
async function open(go: GoRequest = FEATURE) {
  openGo(go);
  render(<BatchDecisionHost />);
  await screen.findByTestId("go-summary");
}
const give = () => userEvent.click(screen.getByTestId("go-give"));

describe("the Go window", () => {
  it("BTD-FR-UKLN, BTD-FR-UXFX, BTD-FR-VGSF: it says what one Go does, gives it with exactly what it showed, and closes", async () => {
    await open();
    expect(screen.getByRole("heading", { name: "Go: Card capture" })).toBeInTheDocument();
    expect(screen.getByTestId("go-summary")).toHaveTextContent("Approves 1 feature and 2 tasks, adds 2 tasks to the plan, starts 2 now.");
    expect(screen.getByTestId("go-row-d2")).toHaveTextContent("after Store the card merges");
    expect(screen.getByTestId("go-left-shelved")).toHaveTextContent("1 on the shelf");
    await give();
    await waitFor(() => expect(batchDecisionRequest()).toBeNull());
    expect(calls("go_factory")).toEqual([
      { scope: FEATURE.scope, planRevision: "rev-1", seen: preview.seen, order: [], hold: [], mergeRule: null },
    ]);
  });

  it("BTD-FR-SKQS, BTD-FR-PFYA: a cleared row takes what waits for it, and the merge choice goes with the Go", async () => {
    await open();
    await userEvent.click(screen.getByRole("checkbox", { name: "In this Go: Store the card" }));
    expect(screen.getByRole("checkbox", { name: "In this Go: Show the card" })).not.toBeChecked();
    // t1 is approved, so it starts with the scope and has nothing to clear.
    expect(screen.queryByRole("checkbox", { name: "In this Go: Tokenize" })).toBeNull();
    expect(screen.getByTestId("go-row-d1")).toHaveTextContent("not in this Go");
    await userEvent.click(screen.getByRole("radio", { name: "Merge when green" }));
    // BTD-FR-ICUG: a read of the plan again keeps what the author chose.
    const reads = calls("preview_factory_go").length;
    act(() => listeners["factory-changed"].forEach((h) => h({ payload: {} })));
    await waitFor(() => expect(calls("preview_factory_go").length).toBe(reads + 1));
    await give();
    await waitFor(() => expect(calls("go_factory")).toHaveLength(1));
    const [call] = calls("go_factory");
    expect((call.seen as { id: string }[]).map((s) => s.id)).toEqual(["f1", "t1"]);
    expect(call.mergeRule).toBe("when_green");
  });

  it("BTD-FR-GKVX: a new order reads the preview again and goes with the Go", async () => {
    await open();
    const row = screen.getByTestId("go-row-d2");
    await userEvent.click(within(row).getByText("Waits for"));
    await userEvent.click(within(row).getByRole("checkbox", { name: "Store the card" }));
    const order = [{ taskId: "d2", after: [] }];
    await waitFor(() => expect(calls("preview_factory_go").some((c) => JSON.stringify(c.order) === JSON.stringify(order))).toBe(true));
    await waitFor(() => expect(screen.getByTestId("go-give")).toBeEnabled());
    await give();
    await waitFor(() => expect(calls("go_factory")[0].order).toEqual(order));
  });

  it("BTD-FR-GKVX: an order that the core refuses says why, and the last order stays", async () => {
    await open();
    const plain = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation((cmd: string, args: { order?: unknown[] }) =>
      cmd === "preview_factory_go" && JSON.stringify(args.order).includes('"d1","after":["d2"]')
        ? Promise.reject({ code: "order_cycle", message: "The tasks wait for each other." })
        : plain(cmd, args),
    );
    const row = screen.getByTestId("go-row-d1");
    await userEvent.click(within(row).getByText("Waits for"));
    await userEvent.click(within(row).getByRole("checkbox", { name: "Show the card" }));
    expect(await screen.findByTestId("go-refusal")).toHaveTextContent("wait for each other");
    await waitFor(() => expect(screen.getByTestId("go-give")).toBeEnabled());
    await give();
    await waitFor(() => expect(calls("go_factory")[0].order).toEqual([]));
  });

  it("BTD-FR-GKVX: after a refused order, the next valid one is taken", async () => {
    await open();
    const plain = invokeMock.getMockImplementation()!;
    let refuse = true;
    invokeMock.mockImplementation((cmd: string, args: unknown) => {
      if (cmd !== "preview_factory_go" || !refuse) return plain(cmd, args);
      refuse = false;
      return Promise.reject({ code: "order_cycle", message: "The tasks wait for each other." });
    });
    const waitsFor = async (id: string, name: string) => {
      const row = screen.getByTestId(`go-row-${id}`);
      await userEvent.click(within(row).getByText("Waits for"));
      await userEvent.click(within(row).getByRole("checkbox", { name }));
    };
    await waitsFor("d1", "Show the card");
    await screen.findByTestId("go-refusal");
    await waitsFor("d2", "Store the card");
    await waitFor(() => expect(screen.getByTestId("go-give")).toBeEnabled());
    expect(screen.queryByTestId("go-refusal")).toBeNull();
    await give();
    await waitFor(() => expect(calls("go_factory")[0].order).toEqual([{ taskId: "d2", after: [] }]));
  });

  it.each([true, false])("BTD-FR-PFYA: Project rule removes the rule of the feature after the Go alone (complete: %s)", async (complete) => {
    state.mergeRule.features = [{ itemId: "f1", rule: "when_green" }];
    await open();
    await userEvent.click(await screen.findByRole("radio", { name: "Project rule: Ask me" }));
    if (!complete) answer = () => Promise.reject({ code: "go_in_progress", message: "Another Go runs. Wait for it." });
    await give();
    await waitFor(() => expect(calls("go_factory")).toHaveLength(1));
    if (complete) {
      await waitFor(() => expect(calls("set_factory_merge_rule")).toEqual([{ scope: { kind: "item", itemId: "f1" }, rule: null }]));
    } else {
      await screen.findByTestId("go-refusal");
      expect(calls("set_factory_merge_rule")).toEqual([]);
    }
  });

  it("BTD-FR-FWGD, BTD-FR-LIFP: a Go that stops because the work changed asks for a new look, and not for Continue", async () => {
    await open();
    const error = { code: "scope_changed", message: "The work changed since you read it.", id: "d1" };
    answer = () => Promise.resolve({ complete: false, step: "approvals", error, statusError: null, state });
    preview.seen = preview.seen.map((x) => (x.id === "d1" ? { ...x, fingerprint: "d1-2" } : x));
    await give();
    expect(await screen.findByTestId("go-refusal")).toHaveTextContent("What is done stays done. Look at it again.");
    expect(within(screen.getByTestId("go-row-d1")).getByText("changed")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Continue" })).toBeNull();
  });

  it("BTD-FR-KNVT: a row opens the text of its task in place", async () => {
    await open();
    await userEvent.click(within(screen.getByTestId("go-row-d1")).getByText("Store the card"));
    expect(await screen.findByText("The card is stored.")).toBeInTheDocument();
  });

  it("BTD-FR-FWGD: a change in the meantime approves nothing, marks what changed, and waits for a new Go", async () => {
    await open();
    answer = () => Promise.reject({ code: "scope_changed", message: "The work changed since you read it.", key: "d1" });
    preview.seen = preview.seen.map((s) => (s.id === "d1" ? { ...s, fingerprint: "d1-2" } : s));
    await give();
    expect(await screen.findByTestId("go-refusal")).toHaveTextContent("Nothing was approved.");
    expect(within(screen.getByTestId("go-row-d1")).getByText("changed")).toBeInTheDocument();
    expect(within(screen.getByTestId("go-row-d2")).queryByText("changed")).toBeNull();
    answer = () => Promise.resolve({ complete: true, step: null, error: null, statusError: null, state });
    await give();
    await waitFor(() => expect(batchDecisionRequest()).toBeNull());
    expect((calls("go_factory")[1].seen as { fingerprint: string }[])[2].fingerprint).toBe("d1-2");
  });

  it("BTD-FR-LIFP: a Go that stops shows where, and Continue makes the same call", async () => {
    await open();
    const partial = factoryState({ items: [...state.items, item("t8", "task", { taskText: { kind: "task", taskId: "d1" } })] });
    answer = () =>
      Promise.resolve({
        complete: false,
        step: "tasks",
        error: { code: "github_unreachable", message: "GitHub does not answer.", id: "d2" },
        statusError: null,
        state: partial,
      });
    await give();
    expect(await screen.findByTestId("go-refusal")).toHaveTextContent("Show the card: GitHub does not answer. What is done stays done.");
    expect(within(screen.getByTestId("go-row-d1")).getByText("done")).toBeInTheDocument();
    answer = () => Promise.resolve({ complete: true, step: null, error: null, statusError: null, state });
    await userEvent.click(screen.getByRole("button", { name: "Continue" }));
    await waitFor(() => expect(batchDecisionRequest()).toBeNull());
    expect(calls("go_factory")[1]).toEqual(calls("go_factory")[0]);
  });

  it("BTD-FR-YIZK, BTD-FR-IPIW: a pause stops the start and not the Go; Start ready only approves nothing", async () => {
    state = { ...state, paused: { reason: "author", at: "2026-12-20T09:00:00Z" } };
    await open();
    expect(await screen.findByTestId("btd-paused")).toHaveTextContent("Nothing starts until you resume.");
    expect(screen.getByRole("button", { name: "Start ready only" })).toBeDisabled();
    expect(screen.getByTestId("go-give")).toBeEnabled();
    cleanup();
    state = { ...state, paused: null };
    await open();
    await userEvent.click(await screen.findByRole("button", { name: "Start ready only" }));
    await waitFor(() => expect(calls("start_factory_runs")).toEqual([{ itemIds: ["t1"], hold: [] }]));
    expect(calls("go_factory")).toHaveLength(0);
    expect(visibleToasts()[0]?.title).toBe("1 run started");
  });

  it("BTD-FR-UKLN, MPV-FR-DSCA: a package shows the texts of its proposal and says that the feature is new", async () => {
    const scope = { kind: "package" as const, discussionId: "d", proposalId: "p", rowKey: "f" };
    preview = {
      ...preview,
      scope,
      seen: [{ id: "f", fingerprint: "1" }, { id: "a", fingerprint: "1" }],
      approves: ["f", "a"],
      creates: [{ id: "a", taskId: null, name: "First", featureId: "f", after: [] }],
      startsNow: ["a"],
      waits: [],
      leftOut: [],
    };
    const texts = new Map([
      ["f", { name: "Alerts", text: "Given an alert." }],
      ["a", { name: "First", text: "It sends one." }],
    ]);
    await open({ scope, name: "Alerts", texts });
    expect(screen.getByRole("heading", { name: "Go: Alerts · new feature" })).toBeInTheDocument();
    await userEvent.click(within(screen.getByTestId("go-row-a")).getByText("First"));
    expect(screen.getByText("It sends one.")).toBeInTheDocument();
    expect(calls("open_task")).toHaveLength(0);
  });

  it.each([
    ["new defect", { makes: "defect", ticket: null }],
    ["ticket #290", { makes: "task", ticket: 290 }],
  ] as const)("BTD-FR-UKLN, BTD-FR-NBJL, BTD-FR-PFYA: a %s of one task is one row with the text of that task, and takes no merge rule", async (words, made) => {
    const scope = { kind: "package" as const, discussionId: "d", proposalId: "p", rowKey: "f" };
    preview = {
      ...preview,
      scope,
      ...made,
      seen: [{ id: "f", fingerprint: "1" }],
      approves: ["f"],
      creates: [],
      startsNow: ["f"],
      waits: [],
      leftOut: [],
    };
    const texts = new Map([
      ["f", { name: "Alerts come twice", text: "One event, two emails." }],
      ["a", { name: "Send one", text: "It sends one." }],
    ]);
    await open({ scope, name: "Alerts come twice", texts });
    expect(screen.getByRole("heading", { name: `Go: Alerts come twice · ${words}` })).toBeInTheDocument();
    expect(screen.getByTestId("go-summary")).toHaveTextContent("Approves 1 task, starts 1 now.");
    await userEvent.click(within(screen.getByTestId("go-row-f")).getByText("Alerts come twice"));
    expect(screen.getByText("It sends one.")).toBeInTheDocument();
    expect(screen.queryByRole("radio", { name: "Merge when green" })).toBeNull();
    await userEvent.click(screen.getByTestId("go-give"));
    await waitFor(() => expect(calls("go_factory")[0]).toMatchObject({ seen: [{ id: "f" }], mergeRule: null }));
  });
});

describe("a change of an agent in the Go window", () => {
  const change = (key: string, taskId: string, after: string) =>
    ({ key, kind: "modify_draft", state: "waiting", blockedBy: null, error: null, result: null, fields: { draftId: taskId, name: "Store the card", item: { id: "f1", name: "Card capture", kind: "feature" }, changes: [{ field: "body", before: "The card is stored.", after }] } }) as unknown as MapPlanRow;
  let held: MapPlanProposal;
  const base = () => invokeMock.getMockImplementation()!;
  beforeEach(() => {
    const renamed = { ...change("c2", "d1", ""), fields: { draftId: "d1", name: "Store the card", item: { id: "f1", name: "Card capture", kind: "feature" }, changes: [{ field: "name", before: "Store the card", after: "Encrypt the card" }] } } as unknown as MapPlanRow;
    held = proposal([change("c1", "d1", "The card is encrypted."), renamed], { id: "pp", discussionId: "batch" });
    const rest = base();
    invokeMock.mockImplementation((cmd: string, args: { rowKey: string }) => {
      if (cmd === "list_factory_inbox") return Promise.resolve([{ kind: "go", proposalRef: { kind: "plan", id: "pp", discussionId: "batch" } }]);
      if (cmd === "list_map_plan_proposals") return Promise.resolve(structuredClone([held]));
      if (cmd === "accept_map_plan_row" || cmd === "reject_map_plan_row") {
        held = withRow(held, args.rowKey, { state: cmd === "accept_map_plan_row" ? "accepted" : "rejected" });
        if (cmd === "accept_map_plan_row") preview.seen = preview.seen.map((s) => (s.id === "d1" ? { ...s, fingerprint: "d1-2" } : s));
        return Promise.resolve(structuredClone(held));
      }
      return rest(cmd, args);
    });
  });

  it("BTD-FR-LZQE, BTD-FR-SHWK: each one shows in the row of its task, and one Go takes it and approves the new text", async () => {
    await open();
    const row = await screen.findByTestId("go-row-d1");
    await waitFor(() => expect(row.querySelector("ins")).toHaveTextContent("encrypted"));
    expect(within(row).getByText(/^changed by /)).toBeInTheDocument();
    expect(row).toHaveTextContent("Encrypt the card");
    expect(within(row).getAllByRole("button", { name: "Undo the change" })).toHaveLength(2);
    expect(screen.getByTestId("go-takes")).toHaveTextContent("Takes 2 changes of");
    await give();
    await waitFor(() => expect(calls("go_factory")).toHaveLength(1));
    expect(calls("go_factory")[0].seen).toContainEqual({ id: "d1", fingerprint: "d1-2" });
    expect(calls("accept_map_plan_row")).toHaveLength(2);
  });

  it("BTD-FR-LZQE, BTD-FR-SHWK: Undo the change rejects it, and the change of a cleared row stays open", async () => {
    await open();
    const row = await screen.findByTestId("go-row-d1");
    for (const left of [1, 0]) {
      await userEvent.click((await within(row).findAllByRole("button", { name: "Undo the change" }))[0]);
      await waitFor(() => expect(within(row).queryAllByRole("button", { name: "Undo the change" })).toHaveLength(left));
    }
    expect(within(row).queryByText(/^changed by /)).toBeNull();
    expect(calls("reject_map_plan_row")).toHaveLength(2);
    await give();
    await waitFor(() => expect(calls("go_factory")).toHaveLength(1));
    expect(calls("accept_map_plan_row")).toEqual([]);
  });

  it("BTD-FR-SHWK: no Go is given where another part of the scope changed with it", async () => {
    await open();
    await screen.findByTestId("go-takes");
    preview.seen = preview.seen.map((s) => (s.id === "t1" ? { ...s, fingerprint: "t1-2" } : s));
    await give();
    expect(await screen.findByTestId("go-refusal")).toHaveTextContent("Nothing was approved.");
    expect(within(screen.getByTestId("go-row-t1")).getByText("changed")).toBeInTheDocument();
    expect(calls("go_factory")).toEqual([]);
  });

  it("BTD-FR-CJYU: a proposal with anything else is no change of a row", () => {
    const rowOf = (id: string) => (id === "d1" ? "d1" : undefined);
    const p = (...rows: MapPlanRow[]) => proposal(rows);
    expect(changesIn(p(change("c1", "d1", "A")), rowOf)?.map((c) => c.id)).toEqual(["d1"]);
    expect(changesIn(p(change("c1", "d1", "A"), change("c2", "other", "B")), rowOf)).toBeNull();
    expect(changesIn(p(change("c1", "d1", "A"), taskRow("n", "New", "Text.")), rowOf)).toBeNull();
  });
});
