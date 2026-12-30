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
import { createRow, modifyRow, proposal, taskRow, ticketRef, withRow } from "../../../test/mapPlanFixtures";
import type { FactoryState, MapPlanProposal, MapPlanRow, NewTaskFields } from "../../../types";
import { resetProposalActsForTest } from "../../../state/mapPlan/proposalActs";
import { resetReadTextsForTest } from "../../../state/mapPlan/readTexts";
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

/** The count of the Go calls, so that a preview after one has another plan revision. */
let given = 0;
/** The answers of the core for the two packages of these tests, less what the author left out. */
const previewOf = ({ scope }: { scope: { rowKey: string } }) => {
  const own = held.rows.filter((r) => r.state === "waiting" && (r.key === scope.rowKey || (r.kind === "new_draft" && r.fields.parentRow === scope.rowKey)));
  return {
    planRevision: `rev-${given + 1}`,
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

function show(rows: MapPlanRow[], state: FactoryState = factoryState({ items: [] }), here = true) {
  held = proposal(rows, { id: "pp-1", discussionId: THREAD_ID });
  backend.state = state;
  Object.assign(backend.answers, {
    list_map_plan_proposals: () => [held],
    preview_factory_go: previewOf,
    accept_map_plan_row: accept,
    reject_map_plan_row: decide("rejected"),
    reject_map_plan_rows: ({ rowKeys }: { rowKeys: string[] }) => {
      rowKeys.forEach((rowKey) => decide("rejected")({ rowKey }));
      return held;
    },
    reopen_map_plan_row: decide("waiting"),
    go_factory: ({ seen }: { seen: { id: string }[] }) => {
      given += 1;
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
      onDiscuss={here ? onDiscuss : null}
      onOpen={onOpen}
    />,
  );
}
const press = async (name: string | RegExp) => {
  const button = await screen.findByRole("button", { name });
  await waitFor(() => expect(button).toBeEnabled());
  await userEvent.click(button);
};
const part = (key: string) => screen.getByTestId(`proposal-part-${key}`);
const update = (rows: MapPlanRow[]) => {
  held = { ...held, rows };
  backend.emit("map-plan-proposals-changed", { discussionId: THREAD_ID });
};

beforeEach(() => {
  backend = dashboardBackend(invokeMock, listeners);
  given = 0;
  resetProposalActsForTest();
  resetReadTextsForTest();
  [onSay, onDiscuss, onOpen].forEach((f) => f.mockReset());
  onSay.mockResolvedValue(true);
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

  it("DPR-FR-CMZE: a part that is new, or that has another title or value, has a mark", async () => {
    const change = modifyRow("c", 7, "Other", [{ field: "body", before: "Old", after: "First" }]);
    show([...PACKAGE, change]);
    await screen.findByText("Read each voice.");
    expect(screen.queryByText("changed")).toBeNull();
    update([
      ...PACKAGE.map((r) => (r.key === "t1" ? task("t1", "All providers", "Read **each** list.", { parentRow: "f" }) : r)),
      task("t3", "One more", "New text.", { parentRow: "f" }),
      modifyRow("c", 7, "Other", [{ field: "body", before: "Old", after: "Second" }]),
    ]);
    expect(await screen.findByText("Gerald changed 3 parts.")).toBeInTheDocument();
    expect(part("t1").querySelector("del")).toHaveTextContent("AI providers");
    expect(within(part("t3")).getByText("new")).toBeInTheDocument();
    expect(within(part("c")).getByText("changed")).toBeInTheDocument();
    expect(within(part("t2")).queryByText("changed")).toBeNull();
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

describe("a ticket", () => {
  const TICKET = [
    createRow("f", "The export must end", {}, { body: "It must end.", type: "Bug", ticket: ticketRef({ title: "Export hangs", body: "It hangs." }) }),
    task("t1", "End the export", "End it in each case.", { parentRow: "f" }),
  ];

  it("DPR-FR-EMTW, DPR-FR-AWMC, DPR-FR-HWSE: a part shows its ticket, what changes in it on GitHub, and the old text", async () => {
    show(TICKET);
    await screen.findByText("End it in each case.");
    expect(part("f")).toHaveTextContent("This also changes the title and the text of ticket #290 on GitHub.");
    expect(part("f").querySelector(".dash-part__name del")).toHaveTextContent("Export hangs");
    expect([...part("f").querySelectorAll("ins")].map((e) => e.textContent).join(" ")).toContain("must end");
    expect(await screen.findByText(/adds ticket #290 and 1 task to the plan/)).toBeInTheDocument();
    backend.answers.open_tracker_link = null;
    await press("Ticket #290");
    await waitFor(() => expect(backend.calls("open_tracker_link")).toEqual([{ url: "https://github.com/acme/widgets/issues/290" }]));
  });

  it("DPR-FR-YFJU: Keep the ticket as it is goes with the Go as an edit, and Take the change brings the change back", async () => {
    show(TICKET);
    await press("Keep the ticket as it is");
    expect(await screen.findByText(/Ticket #290 stays as it is on GitHub/)).toBeInTheDocument();
    // The act that takes it back is the same button, so the focus stays in the page.
    expect(screen.getByRole("button", { name: "Take the change" })).toHaveFocus();
    expect(part("f").querySelector("del")).toBeNull();
    expect(part("t1")).toHaveTextContent("End it in each case.");
    await press("Take the change");
    expect(part("f")).toHaveTextContent("The export must end");
    await press("Keep the ticket as it is");
    await press("Go");
    await waitFor(() => expect(backend.calls("go_factory")).toHaveLength(1));
    expect(backend.calls("go_factory")[0].scope).toMatchObject({ rowKey: "f", edits: [{ rowKey: "f", edits: { title: "Export hangs", body: "It hangs." } }] });
  });

  it("DPR-FR-YFJU: an open editor shows the text that the act sets, and leaving it changes nothing", async () => {
    show(TICKET);
    await press("Edit The export must end");
    await press("Keep the ticket as it is");
    const field = () => within(part("f")).getByRole("textbox", { name: /^Text of/ });
    expect(field()).toHaveValue("It hangs.");
    await userEvent.click(field());
    await userEvent.tab();
    expect(part("f")).toHaveTextContent("Ticket #290 stays as it is on GitHub.");
    await press("Take the change");
    expect(field()).toHaveValue("It must end.");
  });

  it("DPR-FR-EMTW: a ticket that nothing changes shows its text with no mark and no line", async () => {
    show([createRow("f", "Export hangs", {}, { body: "It hangs.", type: "Bug", ticket: ticketRef() }), TICKET[1]]);
    await screen.findByText("End it in each case.");
    expect(part("f")).toHaveTextContent("Existing ticket");
    expect(part("f")).toHaveTextContent("It hangs.");
    expect(part("f").querySelector("del, ins, .dash-part__note")).toBeNull();
  });
});

describe("the decision", () => {
  const second = [createRow("g", "Second", {}, { body: "B." }), task("u1", "Its task", "C.", { parentRow: "g" })];

  it("DPR-FR-GLLQ: the answer of the agent waits until the complete act ended, also where it stopped", async () => {
    show(PACKAGE);
    backend.answers.go_feature_tasks = refuse("plan_unavailable");
    await press("Go");
    await waitFor(() => expect(backend.calls("release_map_plan_follow_up")).toEqual([{ discussionId: THREAD_ID, proposalId: "pp-1" }]));
    const order = invokeMock.mock.calls.map(([name]) => name).filter((n) => /follow_up$|^go_f/.test(n));
    expect(order[0]).toBe("hold_map_plan_follow_up");
    expect(order[order.length - 1]).toBe("release_map_plan_follow_up");
    expect(order).toContain("go_factory");
  });

  it("DPR-FR-YBQI, DCC-FR-JRZT: the Go names what the author saw in each package, and then accepts what is left", async () => {
    const change = modifyRow("c", 7, "Other", [{ field: "priority", before: "low", after: "high" }]);
    show([...PACKAGE, ...second, change]);
    await press("Go");
    await waitFor(() => expect(backend.calls("accept_map_plan_row").map((c) => c.rowKey)).toEqual(["c"]));
    expect(backend.calls("go_factory").map((c) => (c.seen as { id: string }[]).map((s) => s.id))).toEqual([["f", "t1", "t2"], ["g", "u1"]]);
    expect(backend.calls("go_factory")[0]).toMatchObject({ planRevision: "rev-1", order: [], hold: [], mergeRule: null, ...AT });
    expect(backend.calls("go_factory")[1].planRevision).toBe("rev-2");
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
    // The author reads it again, so the act is a new Go.
    expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();
  });

  it("DPR-FR-TLXD: a part that the agent adds while the Go runs is not accepted", async () => {
    show(PACKAGE);
    const give = backend.answers.go_factory as (a: { seen: { id: string }[] }) => unknown;
    backend.answers.go_factory = (args: { seen: { id: string }[] }) => {
      const answer = give(args);
      held = { ...held, rows: [...held.rows, task("late", "Not read", "New text.", { item: { id: "f1", name: "Card capture", kind: "feature" } })] };
      return answer;
    };
    await press("Go");
    expect(await screen.findByRole("alert")).toHaveTextContent("The work changed while you read it.");
    expect(backend.calls("accept_map_plan_row")).toEqual([]);
    expect(backend.calls("go_feature_tasks")).toEqual([]);
  });

  it("DPR-FR-TLXD, DPR-FR-DQSY: after a stop, a Go with an effect that nobody read is not possible", async () => {
    show([...PACKAGE, ...second]);
    const give = backend.answers.go_factory as (a: { seen: { id: string }[] }) => unknown;
    backend.answers.go_factory = (args: { seen: { id: string }[] }) => {
      const answer = give(args);
      backend.answers.preview_factory_go = refuse("io", "GitHub did not answer.");
      return answer;
    };
    await press("Go");
    expect(await screen.findByRole("alert")).toHaveTextContent("GitHub did not answer. What is done stays done.");
    await waitFor(() => expect(screen.getByTestId("proposal-primary")).toBeDisabled());
    expect(backend.calls("accept_map_plan_row")).toEqual([]);
  });

  it.each([
    ["Reject", "reject_map_plan_rows", async () => { await press("Reject…"); await press("Reject"); }],
    ["Leave out", "reject_map_plan_row", () => press("Leave out Voice providers")],
  ])("DPR-FR-DQSY: a %s that stops offers no Go in its place", async (_, command, act) => {
    show(PACKAGE);
    backend.answers[command] = refuse("io", "The file is busy.");
    await act();
    expect(await screen.findByRole("alert")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();
    expect(backend.calls("go_factory")).toEqual([]);
    expect(onSay).not.toHaveBeenCalled();
  });

  it.each([
    ["before the last part", ["f", "t1"], "tasks"],
    ["at the approval, with each part accepted", ["f", "t1", "t2"], "approvals"],
  ])("DPR-FR-DQSY: a Go that stops %s says why, and Try again makes the same call", async (_, done, step) => {
    show(PACKAGE);
    const give = backend.answers.go_factory;
    backend.answers.go_factory = () => {
      done.forEach((rowKey) => accept({ rowKey }));
      return { complete: false, step, error: { code: "io", message: "GitHub did not answer.", id: "t2" } };
    };
    await press("Go");
    expect(await screen.findByRole("alert")).toHaveTextContent("GitHub did not answer. What is done stays done.");
    backend.answers.go_factory = give;
    await press("Try again");
    await waitFor(() => expect(backend.calls("go_factory")).toHaveLength(2));
    const [first, again] = backend.calls("go_factory");
    expect(again).toEqual(first);
  });

  it("DPR-FR-DQSY: a kept call that the core refuses as old is not sent again", async () => {
    show(PACKAGE);
    backend.answers.go_factory = { complete: false, step: "tasks", error: { code: "io", message: "GitHub did not answer.", id: "t2" } };
    await press("Go");
    await screen.findByRole("alert");
    given = 4;
    backend.answers.go_factory = refuse("stale_plan", "The plan changed.");
    await press("Try again");
    await press("Go");
    await waitFor(() => expect(backend.calls("go_factory").map((c) => c.planRevision)).toEqual(["rev-1", "rev-1", "rev-5"]));
  });

  it("DPR-FR-TLXD: an edit after a Go that stopped goes with a new Go, and not with the old call", async () => {
    show(PACKAGE);
    const give = backend.answers.go_factory;
    backend.answers.go_factory = { complete: false, step: "tasks", error: { code: "io", message: "GitHub did not answer.", id: "t2" } };
    await press("Go");
    await screen.findByRole("alert");
    backend.answers.go_factory = give;
    await press("Edit Voice providers");
    const field = screen.getByRole("textbox", { name: "Text of Voice providers" });
    await userEvent.clear(field);
    await userEvent.type(field, "Each voice.");
    await press("Close the edit of Voice providers");
    await press("Try again");
    await waitFor(() => expect(backend.calls("go_factory")).toHaveLength(2));
    expect(backend.calls("go_factory")[1].scope).toMatchObject({ edits: [{ rowKey: "t2", edits: { prompt: "Each voice." } }] });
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

  it("DPR-FR-YBQI, DPR-FR-DQSY: a Go covers the parts that wait and no earlier one, and Try again asks for the approval that is left", async () => {
    const at = { item: { id: "f1", name: "Card capture", kind: "feature" } } as const;
    const earlier = { ...task("old", "Accepted before", "D.", at), state: "accepted", result: { draftId: "d-old" } } as MapPlanRow;
    show([earlier, task("n", "One more", "D.", at)]);
    const out = (...ids: string[]) => ids.map((taskId) => ({ featureId: "f1", taskId, after: [], itemId: null }));
    backend.state = factoryState({ items: [], unpublished: out("d-old", "d-n") });
    backend.answers.go_feature_tasks = () => {
      // The plan has the item now, and the approval failed.
      backend.state = factoryState({ items: [], unpublished: out("d-old") });
      return { complete: false, error: { code: "io", message: "GitHub did not answer." }, tasks: [], statusError: null };
    };
    await press("Go");
    expect(await screen.findByRole("alert")).toHaveTextContent("What is done stays done.");
    backend.answers.go_feature_tasks = { complete: true, error: null, tasks: [], statusError: null };
    await press("Try again");
    const call = { featureId: "f1", taskIds: ["d-n"], approve: true };
    await waitFor(() => expect(backend.calls("go_feature_tasks")).toEqual([call, call]));
  });

  it("DPR-FR-LWFN: a Go on the tasks that an earlier act left out of the plan also approves the new feature", async () => {
    const done = PACKAGE.slice(0, 2).map((r) => ({ ...r, state: "accepted", result: r.kind === "new_draft" ? { draftId: "d-t1" } : { issueNumber: 40 } }) as MapPlanRow);
    show(done, factoryState({ items: [item("issue-40", "feature", { approval: "proposed" })], unpublished: [{ featureId: "issue-40", taskId: "d-t1", after: [], itemId: null }] }));
    backend.answers.approve_factory_item = {};
    await press("Go");
    await waitFor(() => expect(backend.calls("go_feature_tasks")).toEqual([{ featureId: "issue-40", taskIds: ["d-t1"], approve: true }]));
    expect(backend.calls("approve_factory_item")).toEqual([{ itemId: "issue-40", planRevision: "rev-1" }]);
  });

  it("DPR-FR-AZKO: a change of an approved item is accepted and approved again in one act", async () => {
    const state = factoryState({ items: [item("issue-7", "task")] });
    show([modifyRow("c", 7, "Other", [{ field: "body", before: "Old text", after: "New text" }])], state);
    backend.answers.approve_factory_item = refuse("io", "GitHub did not answer.");
    expect(await screen.findByRole("button", { name: "Accept only" })).toBeInTheDocument();
    await press("Accept and approve");
    // The approval that failed is not lost.
    expect(await screen.findByRole("alert")).toHaveTextContent("What is done stays done.");
    backend.answers.approve_factory_item = {};
    await press("Try again");
    const approval = { itemId: "issue-7", planRevision: "rev-1" };
    await waitFor(() => expect(backend.calls("approve_factory_item")).toEqual([approval, approval]));
    const order = invokeMock.mock.calls.map((c) => c[0]).filter((c) => c === "accept_map_plan_row" || c === "approve_factory_item");
    expect(order).toEqual(["accept_map_plan_row", "approve_factory_item", "approve_factory_item"]);
  });

  it("DPR-FR-PNJU: tasks that change the same files open the window for the choice", async () => {
    show(PACKAGE);
    backend.answers.preview_factory_go = (args: never) => ({ ...previewOf(args), overlaps: [{ items: ["t1", "t2"], paths: ["src"] }] });
    await press("Go…");
    expect(batchDecisionRequest()?.go?.scope).toMatchObject({ kind: "package", rowKey: "f" });
    expect(backend.calls("go_factory")).toEqual([]);
  });

  it.each([["Too much.", [["Too much."]]], ["", []]])("DPR-FR-RVEH, INB-FR-CEUV: Reject asks why, rejects the rows as one act with the reason, and tells the agent: '%s'", async (reason, said) => {
    show(PACKAGE);
    await press("Reject…");
    if (reason) await userEvent.type(screen.getByRole("textbox", { name: "Why?" }), reason);
    await press("Reject");
    await waitFor(() => expect(held.rows.every((r) => r.state === "rejected")).toBe(true));
    await waitFor(() => expect(onSay.mock.calls).toEqual(said));
    const [call, ...others] = backend.calls("reject_map_plan_rows");
    expect(others).toEqual([]);
    expect(call).toMatchObject({ discussionId: THREAD_ID, proposalId: "pp-1", rowKeys: ["f", "t1", "t2"] });
    expect((call.decidedAt as { reason?: string }).reason).toBe(reason || undefined);
  });

  it("DPR-FR-WVMJ: a message about a part of a proposal of another discussion goes there from the page", async () => {
    show(PACKAGE, undefined, false);
    expect(await screen.findByRole("note")).toHaveTextContent("Gerald proposed this in another discussion.");
    await press("Discuss AI providers");
    await userEvent.type(screen.getByRole("textbox", { name: "Message about AI providers" }), "Name the file.");
    await press("Send");
    expect(onSay).toHaveBeenCalledWith('About "AI providers": Name the file.');
    expect(await screen.findByRole("button", { name: "Go" })).toBeInTheDocument();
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
