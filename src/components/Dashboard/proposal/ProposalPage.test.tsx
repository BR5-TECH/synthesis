/**
 * The page of a plan proposal (`DPR-dashboard-proposal-review.md`): the text of
 * each part, and what each act of the author sends.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invokeMock(...args) }));
const listeners = vi.hoisted(() => ({}) as Record<string, ((event: { payload: unknown }) => void)[]>);
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, handler: (event: { payload: unknown }) => void) => {
    (listeners[name] ??= []).push(handler);
    return () => void (listeners[name] = (listeners[name] ?? []).filter((h) => h !== handler));
  }),
}));

import { batchDecisionRequest } from "../../../state/batchDecision";
import { dashboardBackend, refuse, THREAD_ID, type DashboardBackend } from "../../../test/dashboardFixtures";
import { factoryState, item, plan } from "../../../test/factoryFixtures";
import { createRow, modifyRow, proposal, taskRow, withRow } from "../../../test/mapPlanFixtures";
import type { FactoryState, MapPlanProposal, MapPlanRow, NewTaskFields } from "../../../types";
import { ProposalPage } from "./ProposalPage";

let backend: DashboardBackend;
let held: MapPlanProposal;
const onSay = vi.fn();
const onDiscuss = vi.fn();
const onOpen = vi.fn();
const AT = { decidedAt: { discussionId: THREAD_ID, commentId: "c1" } };

const task = (key: string, name: string, body: string, fields: Partial<NewTaskFields>): MapPlanRow => {
  const row = taskRow(key, name, body);
  Object.assign(row.fields, fields);
  return row;
};
const PACKAGE = [
  createRow("f", "Model lists", {}, { body: "### S1 Refresh\n\n```gherkin\nScenario: a new model shows\n  Given a new model\n  Then the selector shows it\n```" }),
  task("t1", "AI providers", "Read **each** list.", { parentRow: "f" }),
  task("t2", "Voice providers", "Read each voice.", { parentRow: "f", after: [{ row: "t1" }] }),
];

/** The preview that the core would give for a package, less what the author left out. */
const previewOf = ({ scope }: { scope: { rowKey: string } }) => {
  const own = held.rows.filter((r) => r.state === "waiting" && (r.key === scope.rowKey || (r.kind === "new_draft" && r.fields.parentRow === scope.rowKey)));
  return {
    planRevision: "rev-1",
    seen: own.map((r) => ({ id: r.key, fingerprint: r.key })),
    approves: own.map((r) => r.key),
    creates: own.filter((r) => r.kind === "new_draft").map((r) => ({ id: r.key, taskId: null, name: r.key, featureId: scope.rowKey, after: [] })),
    startsNow: ["t1"],
    waits: [],
    leftOut: [],
    overlaps: [],
  };
};
const decide = (state: MapPlanRow["state"]) => (args: { rowKey: string }) => {
  const row = held.rows.find((r) => r.key === args.rowKey);
  const result = state === "accepted" ? (row?.kind === "new_draft" ? { draftId: `d-${row.key}` } : { issueNumber: 40 }) : null;
  held = withRow(held, args.rowKey, { state, result });
  return held;
};
const accept = (args: { rowKey: string }) => decide("accepted")(args);

function show(rows: MapPlanRow[], state: FactoryState = factoryState({ items: [] })) {
  held = proposal(rows, { id: "pp-1", discussionId: THREAD_ID });
  backend.state = state;
  Object.assign(backend.answers, {
    list_map_plan_proposals: () => [held],
    preview_factory_go: previewOf,
    accept_map_plan_row: accept,
    reject_map_plan_row: decide("rejected"),
    reopen_map_plan_row: decide("waiting"),
    go_factory: ({ seen }: { seen: { id: string }[] }) => {
      seen.forEach(({ id }) => accept({ rowKey: id }));
      return { complete: true, error: null, step: null, statusError: null };
    },
    go_feature_tasks: { complete: true, error: null, tasks: [], statusError: null },
  });
  return render(
    <ProposalPage
      discussionId={THREAD_ID}
      proposalId="pp-1"
      at={{}}
      factory={state}
      plan={plan()}
      agent="Gerald"
      onDecided={vi.fn()}
      onSay={onSay}
      onDiscuss={onDiscuss}
      onOpen={onOpen}
    />,
  );
}
const press = async (name: string | RegExp) => userEvent.click(await screen.findByRole("button", { name }));
const part = (key: string) => screen.getByTestId(`proposal-part-${key}`);
const update = (rows: MapPlanRow[]) => {
  held = { ...held, rows };
  backend.emit("map-plan-proposals-changed", { discussionId: THREAD_ID });
};

beforeEach(() => {
  backend = dashboardBackend(invokeMock, listeners);
  [onSay, onDiscuss, onOpen].forEach((f) => f.mockReset());
});
afterEach(cleanup);

describe("the parts", () => {
  it("DPR-FR-SEAJ, DPR-FR-NFQX, DPR-FR-ESGD: each text shows in full, a scenario has its steps, and the foot says what the Go does", async () => {
    show(PACKAGE);
    expect(await screen.findByRole("region", { name: "a new model shows" })).toHaveTextContent("Givena new modelThenthe selector shows it");
    expect(within(part("t1")).getByText("each").tagName).toBe("STRONG");
    expect(part("t2")).toHaveTextContent("Task 2after task 1");
    expect(await screen.findByText(/adds the feature and 2 tasks to the plan, approves them, and starts task 1/)).toBeInTheDocument();
  });

  it("DPR-FR-CMZE: a text that the agent changes shows with marks against the one that the author saw", async () => {
    show(PACKAGE);
    await screen.findByText("Read each voice.");
    update(PACKAGE.map((r) => (r.key === "t2" ? task("t2", "Voice providers", "Read each language.", { parentRow: "f" }) : r)));
    await waitFor(() => expect(part("t2").querySelector("del")).toHaveTextContent("voice"));
    expect(part("t2").querySelector("ins")).toHaveTextContent("language");
    expect(screen.getByText("Gerald changed 1 part: Voice providers.")).toBeInTheDocument();
    await press("Show the text without marks");
    expect(part("t2").querySelector("del")).toBeNull();
    expect(part("t2")).toHaveTextContent("Read each language.");
  });

  it("DPR-FR-GOTB: an edit of a text goes with the Go, and is not marked as a change of the agent", async () => {
    show(PACKAGE);
    await press("Edit AI providers");
    const field = screen.getByRole("textbox", { name: "Text of AI providers" });
    await userEvent.clear(field);
    await userEvent.type(field, "My text.");
    await press("Close the edit of AI providers");
    expect(part("t1")).toHaveTextContent("My text.");
    expect(screen.queryByText(/Gerald changed/)).toBeNull();
    await waitFor(() => expect(screen.getByTestId("proposal-primary")).toBeEnabled());
    await press("Go");
    await waitFor(() => expect(backend.calls("go_factory")).toHaveLength(1));
    expect(backend.calls("go_factory")[0].scope).toMatchObject({ rowKey: "f", edits: [{ rowKey: "t1", edits: { prompt: "My text." } }] });
  });

  it("DPR-FR-KDNW, DPR-FR-XRAV: a part goes to the next message, and one that is left out takes the ones that wait for it", async () => {
    show(PACKAGE);
    await press("Discuss AI providers");
    expect(onDiscuss).toHaveBeenCalledWith("AI providers");
    await press("Leave out AI providers");
    await waitFor(() => expect(backend.calls("reject_map_plan_row").map((c) => c.rowKey)).toEqual(["t2", "t1"]));
    await press("Take back Voice providers");
    await waitFor(() => expect(backend.calls("reopen_map_plan_row").map((c) => c.rowKey)).toEqual(["t1", "t2"]));
  });
});

describe("the decision", () => {
  const second = [createRow("g", "Second", {}, { body: "B." }), task("u1", "Its task", "C.", { parentRow: "g" })];

  it("DPR-FR-YBQI, DCC-FR-JRZT: the Go names what the author saw in each package, and then accepts what is left", async () => {
    const change = modifyRow("c", 7, "Other", [{ field: "priority", before: "low", after: "high" }]);
    show([...PACKAGE, ...second, change]);
    await press("Go");
    await waitFor(() => expect(backend.calls("accept_map_plan_row").map((c) => c.rowKey)).toEqual(["c"]));
    expect(backend.calls("go_factory").map((c) => (c.seen as { id: string }[]).map((s) => s.id))).toEqual([["f", "t1", "t2"], ["g", "u1"]]);
    expect(backend.calls("go_factory")[0]).toMatchObject({ planRevision: "rev-1", order: [], hold: [], mergeRule: null, ...AT });
  });

  it("DPR-FR-TLXD: a later package whose text changed while the Go ran stops it", async () => {
    show([...PACKAGE, ...second]);
    const give = backend.answers.go_factory as (a: { seen: { id: string }[] }) => unknown;
    backend.answers.go_factory = (args: { seen: { id: string }[] }) => {
      const answer = give(args);
      held = withRow(held, "u1", { fields: { ...second[1].fields, body: "Something else." } as never });
      return answer;
    };
    await press("Go");
    expect(await screen.findByRole("alert")).toHaveTextContent("The work changed while you read it. Look at it again. What is done stays done.");
    expect(backend.calls("go_factory")).toHaveLength(1);
  });

  it("DPR-FR-DQSY: a Go that stops says why, and Try again makes the same call", async () => {
    show(PACKAGE);
    const give = backend.answers.go_factory;
    backend.answers.go_factory = { complete: false, step: "tasks", error: { code: "io", message: "GitHub did not answer.", id: "t2" } };
    await press("Go");
    expect(await screen.findByRole("alert")).toHaveTextContent("GitHub did not answer. What is done stays done.");
    backend.answers.go_factory = give;
    await press("Try again");
    await waitFor(() => expect(backend.calls("go_factory")).toHaveLength(2));
    const [first, again] = backend.calls("go_factory");
    expect(again).toEqual(first);
  });

  it("DPR-FR-MCWG: Add to the plan only adds the tasks with no approval, and gives no Go", async () => {
    show(PACKAGE);
    backend.state = factoryState({ items: [], unpublished: ["t1", "t2"].map((k) => ({ featureId: "issue-40", taskId: `d-${k}`, after: [], itemId: null })) });
    await press("Add to the plan only");
    await waitFor(() => expect(backend.calls("go_feature_tasks")).toEqual([{ featureId: "issue-40", taskIds: ["d-t1", "d-t2"], approve: false }]));
    expect(backend.calls("go_factory")).toEqual([]);
  });

  it("DPR-FR-YBQI: a new task of a feature of the plan takes one act, and no second Go", async () => {
    show([task("n", "One more", "D.", { item: { id: "f1", name: "Card capture", kind: "feature" } })]);
    backend.state = factoryState({ items: [], unpublished: [{ featureId: "f1", taskId: "d-n", after: [], itemId: null }] });
    await press("Go");
    await waitFor(() => expect(backend.calls("go_feature_tasks")).toEqual([{ featureId: "f1", taskIds: ["d-n"], approve: true }]));
  });

  it("DPR-FR-AZKO: a change of an approved item is accepted and approved again in one act", async () => {
    const state = factoryState({ items: [item("issue-7", "task")] });
    show([modifyRow("c", 7, "Other", [{ field: "body", before: "Old text", after: "New text" }])], state);
    backend.answers.approve_factory_item = {};
    expect(await screen.findByRole("button", { name: "Accept only" })).toBeInTheDocument();
    await press("Accept and approve");
    await waitFor(() => expect(backend.calls("approve_factory_item")).toEqual([{ itemId: "issue-7", planRevision: "rev-1" }]));
    expect(backend.calls("accept_map_plan_row")).toHaveLength(1);
  });

  it("DPR-FR-PNJU: tasks that change the same files open the window for the choice", async () => {
    show(PACKAGE);
    backend.answers.preview_factory_go = (args: never) => ({ ...previewOf(args), overlaps: [{ items: ["t1", "t2"], paths: ["src"] }] });
    await press("Go…");
    expect(batchDecisionRequest()?.go?.scope).toMatchObject({ kind: "package", rowKey: "f" });
    expect(backend.calls("go_factory")).toEqual([]);
  });

  it("DPR-FR-RVEH: Reject asks what is wrong, and the text goes to the agent after the rows are rejected", async () => {
    show(PACKAGE);
    await press("Reject…");
    await userEvent.type(screen.getByRole("textbox", { name: "What is wrong" }), "Too much.");
    await press("Reject");
    await waitFor(() => expect(onSay).toHaveBeenCalledWith("Too much."));
    expect(held.rows.every((r) => r.state === "rejected")).toBe(true);
  });

  it("DPR-FR-DQSY: a preview that the core refuses gives no Go, and says why", async () => {
    show(PACKAGE);
    backend.answers.preview_factory_go = refuse("io", "GitHub did not answer.");
    expect(await screen.findByText("GitHub did not answer.")).toBeInTheDocument();
    expect(screen.getByTestId("proposal-primary")).toBeDisabled();
  });

  it("DPR-FR-LWFN: a decided page has the state of each part and the way to it, and no act", async () => {
    const done = { state: "accepted" as const, result: { draftId: "d-t1" } };
    const running = item("t1", "task", { status: "running", taskText: { kind: "task", taskId: "d-t1" } });
    show([{ ...PACKAGE[1], ...done } as MapPlanRow], factoryState({ items: [running], unpublished: [] }));
    expect(await screen.findByText("an agent works on it")).toBeInTheDocument();
    await press("Open AI providers");
    expect(onOpen).toHaveBeenCalledWith(running);
    expect(screen.queryByTestId("proposal-primary")).toBeNull();
    expect(screen.queryByRole("button", { name: /^Edit/ })).toBeNull();
  });
});
