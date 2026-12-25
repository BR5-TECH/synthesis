/** The Go window (`BTD-batch-decision.md`). */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invokeMock(...args) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));

import { resetLogBufferForTest } from "../../logging";
import { batchDecisionRequest, openGo, resetBatchDecisionForTest, type GoRequest } from "../../state/batchDecision";
import { resetToasts, visibleToasts } from "../../state/toasts";
import { factoryState, item, PLAN_DOC } from "../../test/factoryFixtures";
import type { FactoryState, GoAnswer, GoPreview } from "../../types";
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
      item("f1", "feature", { hld: ["FA-5"], approval: "proposed", changeRequest: null, status: "not_approved" }),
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
      { id: "d1", draftId: "d1", name: "Store the card", featureId: "f1", after: [] },
      { id: "d2", draftId: "d2", name: "Show the card", featureId: "f1", after: ["d1"] },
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
      case "open_draft":
        return Promise.resolve({ id: "d1", name: "Store the card", promptPath: "p.md" });
      case "load_draft_file_contents":
        return Promise.resolve({ body: "The card is stored.", checksum: "c" });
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
    expect(screen.getByTestId("go-summary")).toHaveTextContent("Approves 1 feature and 2 change requests, creates 2 tasks, starts 2 now.");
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
    expect(screen.getByTestId("go-row-d1")).toHaveTextContent("not in this Go");
    await userEvent.click(screen.getByRole("radio", { name: "Merge when green" }));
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
    const order = [{ draftId: "d2", after: [] }];
    await waitFor(() => expect(calls("preview_factory_go").some((c) => JSON.stringify(c.order) === JSON.stringify(order))).toBe(true));
    await give();
    await waitFor(() => expect(calls("go_factory")[0].order).toEqual(order));
  });

  it("BTD-FR-KNVT: a row opens the text of its change request in place", async () => {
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
    const partial = factoryState({ items: [...state.items, item("t8", "task", { changeRequest: { kind: "draft", draftId: "d1" } })] });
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
      creates: [{ id: "a", draftId: null, name: "First", featureId: "f", after: [] }],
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
    expect(calls("open_draft")).toHaveLength(0);
  });
});
