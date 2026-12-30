/** The page of a drift check (`DRV-drift-review.md`): the small corrections, missing tests, features, and a text that is written again. */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invokeMock(...args) }));
const handlers = vi.hoisted(() => new Map<string, (event: { payload: unknown }) => void>());
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, handler: (event: { payload: unknown }) => void) => {
    handlers.set(name, handler);
    return () => void handlers.delete(name);
  }),
}));

import { resetLogBufferForTest } from "../../logging";
import { resetDriftChecksForTest } from "../../state/driftChecks";
import { configureFactoryShell, type FactoryShellRoutes } from "../../state/factoryTabs";
import { resetMainBranchWriteForTest } from "../../state/mainBranchWrite";
import { setMessageSubject } from "../../state/messageSubject";
import { checkOf, differenceOf, driftCore, partOf } from "../../test/drift";
import { makeDriftRun, makeQueue } from "../../test/graduationFixtures";
import type { DriftCheck, DriftDifference } from "../../types";
import { DriftPage } from "./DriftPage";

let core: ReturnType<typeof driftCore>;
let more: Record<string, unknown>;
const onShowCheck = vi.fn();
const calls = (cmd: string) => invokeMock.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1] as Record<string, unknown>);
const answers = () => calls("decide_drift").map((c) => c.answers);
const press = (name: string | RegExp) => userEvent.click(screen.getByRole("button", { name }));
const title = (name: string | RegExp) => screen.findByRole("heading", { name });
const small = (id: string, over: Partial<DriftDifference> = {}) => differenceOf(id, "small", over);
const changed = () => handlers.get("drift-changed")?.({ payload: { checkId: "dc1", running: false, open: 0 } });

beforeEach(() => {
  resetLogBufferForTest();
  resetDriftChecksForTest();
  resetMainBranchWriteForTest();
  setMessageSubject(null);
  handlers.clear();
  onShowCheck.mockClear();
  more = {};
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string, args: Record<string, unknown> = {}) => {
    if (cmd === "append_log_records") return Promise.resolve();
    const answer = cmd in more ? more[cmd] : core.answer(cmd, args);
    return answer === undefined ? Promise.reject(new Error(`unexpected ${cmd}`)) : Promise.resolve(answer);
  });
});
afterEach(() => {
  cleanup();
  configureFactoryShell(null);
});

async function show(check: DriftCheck) {
  core = driftCore(check);
  render(<DriftPage checkId="dc1" agent="Gerald" onShowFile={vi.fn()} onShowCheck={onShowCheck} />);
  await screen.findByRole("heading");
}

describe("Small corrections", () => {
  it("DRV-FR-IYWP, DRV-FR-DROF, DRV-FR-PFOO: the rows show their recommended answer alone, and one act takes them", async () => {
    await show(checkOf([small("a"), small("b", { recommended: { answer: "built", reason: "" } })]));
    expect(within(screen.getByRole("list", { name: "Steps" })).getAllByRole("button").map((b) => b.textContent)).toEqual(["Small corrections, 2 open"]);
    expect(screen.getAllByTestId("drift-row").map((row) => row.textContent)).toEqual(["Statement a.Build it", "Statement b.Drop it"]);
    expect(screen.queryByRole("button", { name: "This is not right" })).toBeNull();
    await press("Take these 2");
    expect(answers()).toEqual([[
      { id: "a", answer: "design", basis: "basis a" },
      { id: "b", answer: "built", basis: "basis b" },
    ]]);
    expect(await screen.findByText(/2 small corrections taken\./)).toBeInTheDocument();
  });

  it("DRV-FR-IYWP, DRV-FR-QITE: an open row has the quotes, the other answer for this row alone, and This is not right", async () => {
    await show(checkOf([small("a"), small("b"), small("c")]));
    await press(/^Statement a\./);
    expect(screen.getByTestId("drift-says")).toHaveTextContent("The author merges by hand.");
    // A level that says nothing has no line here.
    expect(screen.getByTestId("drift-says")).not.toHaveTextContent("Says nothing");
    await press(/^Drop it/);
    expect(answers()).toEqual([[{ id: "a", answer: "built", basis: "basis a" }]]);
    await title("2 small corrections");
    await press(/^Statement b\./);
    await press("This is not right");
    expect(await screen.findByText("Moved to Your call")).toBeInTheDocument();
    await press("Take this one");
    expect(answers()[1]).toEqual([{ id: "c", answer: "design", basis: "basis c" }]);
    expect(await title("Question b?")).toBeInTheDocument();
  });

  it("DRV-FR-AOIG, DRV-FR-VPAJ: the work of the other steps can be planned while they are open", async () => {
    await show(checkOf([small("a"), differenceOf("m", "missing_work", { state: "to_plan" })]));
    expect(screen.getByRole("button", { name: "Take this one" })).toHaveClass("btn--primary");
    await press("Plan the work");
    expect(calls("plan_drift_work")).toEqual([{ checkId: "dc1" }]);
  });
});

it("DRV-FR-PZRR: a missing test has choices of its own, and its statement opens the behaviors", async () => {
  const behaviors = [{ text: "A late refund is refused.", ref: "CAP-FR-31", path: "specifications/CAP.md", quote: "It is refused." }];
  await show(checkOf([differenceOf("t", "missing_test", { behaviors })]));
  const choices = within(screen.getByRole("radiogroup", { name: "Statement t." }));
  expect(choices.getAllByRole("radio").map((radio) => radio.textContent)).toEqual(["Add tests", "Not needed", "Later"]);
  expect(screen.queryByTestId("drift-behaviors")).toBeNull();
  await press("Statement t.");
  expect(screen.getByTestId("drift-behaviors")).toHaveTextContent("A late refund is refused.It is refused.CAP-FR-31 in CAP.md");
  await userEvent.click(choices.getByRole("radio", { name: "Not needed" }));
  expect(screen.getByText("no tests for 1 part")).toBeInTheDocument();
  await press("Continue");
  expect(answers()).toEqual([[{ id: "t", answer: "built", basis: "basis t" }]]);
});

it("DRV-FR-ZLVO: the quote of a feature leads to its plan item by its name, and a test to its file", async () => {
  const [openTab, showPlanItem, openFile] = [vi.fn(), vi.fn(), vi.fn()];
  configureFactoryShell({ openTab, showPlanItem, openFile } as unknown as FactoryShellRoutes);
  const items = [
    { id: "f1", kind: "feature", name: "Refunds" },
    { id: "t1", kind: "task", name: "Refund form", parentId: "f1" },
  ];
  more = {
    get_delivery_source: { kind: "github" },
    load_github_delivery_plan: { document: { version: 3, name: "Plan", references: [], items, edges: [] } },
  };
  const side = (level: "feature" | "test", ref: string | null, path: string | null) => ({ level, ref, path, line: null, quote: `The ${level}.` });
  await show(checkOf([differenceOf("c", "your_call", { sides: [side("feature", "f1", null), side("feature", "t1", null), side("test", null, "tests/refund.rs")] })]));
  await press("Show what each one says");
  await userEvent.click(await screen.findByRole("button", { name: "Refunds in the plan" }));
  expect(openTab).toHaveBeenCalledWith({ kind: "plan_feature", itemId: "f1" }, "Feature");
  await press("Refund form in the plan");
  expect(showPlanItem).toHaveBeenCalledWith("t1");
  await press("refund.rs");
  expect(openFile).toHaveBeenCalledWith("tests/refund.rs");
});

describe("a text that does not fit any more", () => {
  const refuse = { b: { code: "text_changed", message: "", by: "answer" as const } };

  it("DRV-FR-DFCK: the agent writes it again, the act leaves it out until then, and the new text shows open with its mark", async () => {
    await show(checkOf([differenceOf("a", "old_text"), differenceOf("b", "old_text"), differenceOf("c", "old_text")]));
    core.refuse = { ...refuse, c: { code: "proposal_pending", message: "" } };
    await press("Update the HLD in 3 places");
    expect(await screen.findByText(/Another answer of yours changed this sentence\./)).toBeInTheDocument();
    await press("Ask Gerald for a new text");
    expect(await screen.findByText("Gerald writes it again.")).toBeInTheDocument();
    expect(calls("rewrite_drift")).toEqual([{ checkId: "dc1", id: "b" }]);
    await press("Update the HLD in 1 place");
    expect(answers()[1]).toEqual([{ id: "c", answer: "built", basis: "basis c" }]);
    core.change("b", { rewriting: false, basis: "new", statement: "The new text." });
    changed();
    expect(await screen.findByText(/^This text is new\./)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /^The new text\./ })).toHaveAttribute("aria-expanded", "true");
    await press("Update the HLD in 1 place");
    expect(answers()[2]).toEqual([{ id: "b", answer: "built", basis: "new" }]);
  });

  it("DRV-FR-DFCK: a question waits for its text, and the page asks it again when the text is there", async () => {
    await show(checkOf([differenceOf("b", "your_call"), differenceOf("s", "small")]));
    core.refuse = refuse;
    await press(/^Drop it/);
    await userEvent.click(await screen.findByRole("button", { name: "Ask Gerald for a new text" }));
    await screen.findByText("Gerald writes it again.");
    expect(screen.getByRole("button", { name: /^Drop it/ })).toBeDisabled();
    await press("Decide later");
    await title("1 small correction");
    await press("Take this one");
    await title("You left 1 for later");
    core.change("b", { rewriting: false, basis: "new" });
    changed();
    expect(await title("Question b?")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /^Drop it/ })).toBeEnabled();
  });
});

describe("the end", () => {
  const parts = [partOf("Merges", { notChecked: [{ what: "The key", why: "It is not in the repository." }] }), partOf("Trust", { state: "not_checked", cause: "launch_failed" })];

  it("DRV-FR-WSFY, DRV-FR-LAHW: what was not checked is one line at the end, and no step shows it", async () => {
    await show(checkOf([small("a")], { planned: 2 }, parts));
    expect(screen.queryByText(/not checked/)).toBeNull();
    await press("Take this one");
    expect(await screen.findByText(/^2 things were not checked\./)).toBeInTheDocument();
    expect(screen.getByText("2 more promises are in open tasks.")).toBeInTheDocument();
    expect(screen.queryByText("The key")).toBeNull();
    await press("Show them");
    expect(screen.getAllByRole("term").map((term) => term.parentElement?.textContent)).toEqual([
      "MergesThe keyIt is not in the repository.",
      "TrustThe full partBecause the agent turn could not start.",
    ]);
  });

  it("DRV-FR-TJEM, DCC-FR-NWSK: a paused check says why, and Continue goes on in its run", async () => {
    const run = makeDriftRun("run-1", "interrupted", { interruption: { reason: "author_pause", at: "2026-12-28T10:20:00Z", detail: "" } });
    more = { list_graduation_queue: makeQueue([run]), continue_graduation_run: run };
    await show(checkOf([], { state: "stopped", end: null }, [partOf("Merges"), partOf("Trust", { state: "waiting" })]));
    expect(await screen.findByText("The check stopped, because you paused it.")).toBeInTheDocument();
    await press("Continue");
    expect(calls("continue_graduation_run")).toEqual([{ runId: "run-1" }]);
    expect(calls("start_drift_check")).toEqual([]);
  });

  it("DRV-FR-PUZE: a check that found known differences alone never says that the HLD is true, and leads to them", async () => {
    await show(checkOf([], { knownOpen: 3 }));
    expect(await title("Nothing new")).toBeInTheDocument();
    core.others = [{ ...checkOf([small("x")]).summary, id: "dc4" }];
    await press("Show them");
    await waitFor(() => expect(onShowCheck).toHaveBeenCalledWith("dc4"));
  });
});
