/** The page of a drift check (`DRV-drift-review.md`), on a core with fixed answers. */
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

import { flushLogs, resetLogBufferForTest } from "../../logging";
import { resetDriftChecksForTest } from "../../state/driftChecks";
import { currentMainBranchWrite, resetMainBranchWriteForTest, settleMainBranchWrite } from "../../state/mainBranchWrite";
import { readMessageSubject, setMessageSubject } from "../../state/messageSubject";
import { configureDriftShell } from "../../state/driftFiles";
import { configureFactoryShell, takeHldRequest, type FactoryShellRoutes } from "../../state/factoryTabs";
import { FactoryTabSurface } from "../Factory/tabs/FactoryTabView";
import { checkOf, differenceOf, driftCore, partOf } from "../../test/drift";
import { mainGuard, scriptedReads } from "../../test/mainBranchWriteFixtures";
import type { DriftCheck, DriftDifference } from "../../types";
import { DriftPage } from "./DriftPage";

let core: ReturnType<typeof driftCore>;
const onShowFile = vi.fn();
const onShowCheck = vi.fn();
const calls = (cmd: string) => invokeMock.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1] as Record<string, unknown>);
const answers = () => calls("decide_drift").map((c) => c.answers);
const button = (name: string | RegExp) => screen.getByRole("button", { name });
const press = (name: string | RegExp) => userEvent.click(button(name));
const title = (name: string | RegExp) => screen.findByRole("heading", { name });
const old = (id: string, over: Partial<DriftDifference> = {}) => differenceOf(id, "old_text", over);
const miss = (id: string, over: Partial<DriftDifference> = {}) => differenceOf(id, "missing_work", over);
const call = (id: string, over: Partial<DriftDifference> = {}) => differenceOf(id, "your_call", over);

beforeEach(() => {
  resetLogBufferForTest();
  resetDriftChecksForTest();
  resetMainBranchWriteForTest();
  setMessageSubject(null);
  handlers.clear();
  onShowFile.mockClear();
  onShowCheck.mockClear();
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string, args: Record<string, unknown> = {}) => {
    if (cmd === "append_log_records") return Promise.resolve();
    const answer = core.answer(cmd, args);
    return answer === undefined ? Promise.reject(new Error(`unexpected ${cmd}`)) : Promise.resolve(answer);
  });
});
afterEach(() => {
  cleanup();
  configureDriftShell(null);
  configureFactoryShell(null);
});
const changed = () => handlers.get("drift-changed")?.({ payload: { checkId: "dc1", running: false, open: 0 } });

async function show(check: DriftCheck, sent?: number) {
  core = driftCore(check);
  const page = (n: number | undefined) => <DriftPage checkId="dc1" agent="Gerald" sent={n} onShowFile={onShowFile} onShowCheck={onShowCheck} />;
  const { rerender } = render(page(sent));
  await screen.findByRole("heading");
  return (n: number) => rerender(page(n));
}

describe("Old text", () => {
  it("DRV-FR-ZACW, DRV-FR-ZDSK, DRV-FR-SHCD, DRV-FR-VWEJ, DRF-FR-ODFD: one act confirms the 10 rows that show, and the next ones take the focus", async () => {
    await show(checkOf([...Array.from({ length: 11 }, (_, i) => old(`o${i + 1}`)), miss("m")]));
    expect(await title("You decided 11 things later than the HLD")).toBeInTheDocument();
    expect(screen.getByText(/The first 10 show here\./)).toBeInTheDocument();
    const rows = screen.getAllByTestId("drift-row");
    expect(rows).toHaveLength(10);
    // The first row is open with its marked words, and each other one is closed.
    expect(rows[0]).toHaveTextContent("You decided this in Pull requests.");
    expect(rows[0].querySelector("[data-mode=edit] del")).not.toBeNull();
    expect(rows[0].querySelector("[data-mode=edit] ins")).not.toBeNull();
    expect(screen.getAllByRole("button", { expanded: true })).toHaveLength(1);

    await press("Update the HLD in 10 places");
    expect(answers()).toEqual([Array.from({ length: 10 }, (_, i) => ({ id: `o${i + 1}`, answer: "built", basis: `basis o${i + 1}` }))]);
    const next = await title("You decided 1 thing later than the HLD");
    await waitFor(() => expect(next).toHaveFocus());
    expect(screen.getAllByTestId("drift-row")).toHaveLength(1);

    // DRV-FR-APTU.
    expect(screen.getByText(/The HLD is updated in 10 places\./)).toBeInTheDocument();
    await press("Undo");
    expect(calls("undo_drift")).toEqual([{ checkId: "dc1", ids: Array.from({ length: 10 }, (_, i) => `o${i + 1}`) }]);
    expect(await title("You decided 11 things later than the HLD")).toBeInTheDocument();
  });

  it("DRV-FR-QITE: This is not right moves the row out of the act, and it stands there until the act", async () => {
    await show(checkOf([old("a"), old("b")]));
    await press("This is not right");
    expect(calls("question_drift")).toEqual([{ checkId: "dc1", id: "a" }]);
    expect(await screen.findByText("Moved to Your call")).toBeInTheDocument();
    await press("Update the HLD in 1 place");
    expect(answers()).toEqual([[{ id: "b", answer: "built", basis: "basis b" }]]);
    expect(await title("Question a?")).toBeInTheDocument();
  });

  it("MBW-FR-YSMC, DRF-FR-FGMR: an entry that the core refuses for a main branch goes again after the confirmation, and no other one does", async () => {
    // The guard of the branch asks nothing. The HLD file is in another repository, and the core knows.
    await show(checkOf([old("a"), old("b")]));
    const guard = mainGuard({ repository: "design" });
    core.refuse = { b: { code: "main_branch_write_unconfirmed", message: "", guard } };
    await press("Update the HLD in 2 places");
    await waitFor(() => expect(currentMainBranchWrite()?.guard).toEqual(guard));
    settleMainBranchWrite(true);
    expect(await title("The HLD is true again for what was checked")).toBeInTheDocument();
    expect(answers().map((sent) => (sent as { id: string }[]).map((a) => a.id))).toEqual([["a", "b"], ["b"]]);
    expect(screen.getByText(/The HLD is updated in 2 places\./)).toBeInTheDocument();
  });

  it.each<[string, string, string, string | null]>([
    ["a diagram", "flowchart TD\n  a --> b", "flowchart TD\n  a --> archive", "A diagram changes too."],
    ["a piece of a diagram", "a[Work] --> b[Merge]", "a[Work] --> c[Pull request]", "A diagram changes too."],
    ["a long text", "x".repeat(400), "y".repeat(401), "A long text changes too."],
    ["a text at the limit", "x".repeat(400), "y".repeat(400), null],
  ])("DRV-FR-SQHV: %s", async (_name, before, after, line) => {
    const { answers: both } = old("a");
    await show(checkOf([old("a", { answers: { ...both, built: { ...both.built, edits: [{ path: "docs/HLD.md", heading: null, old: before, new: after }] } } })]));
    const row = screen.getByTestId("drift-row");
    if (line === null) {
      expect(row).toHaveTextContent(after);
      return;
    }
    expect(row).toHaveTextContent(line);
    expect(row).not.toHaveTextContent(after.slice(-6));
    await press("Show it");
    expect(row).toHaveTextContent(after.slice(-6));
    expect(row).toContainElement(document.activeElement as HTMLElement);
  });

  it("DRV-FR-ZACW: four edits show two at first, and an added text names its heading", async () => {
    const { answers: both } = old("a");
    const edits = ["One.", "Two.", "Three.", "Four."].map((next, i) => ({ path: "docs/HLD.md", heading: i === 0 ? "Refunds" : null, old: i === 0 ? "" : "Old.", new: next }));
    await show(checkOf([old("a", { answers: { ...both, built: { ...both.built, edits } } })]));
    expect(screen.getByText("New under Refunds")).toBeInTheDocument();
    expect(screen.getByTestId("drift-row")).not.toHaveTextContent("Three");
    await press("Show the other 2");
    expect(screen.getByTestId("drift-row")).toHaveTextContent("Three");
  });

  it("PCR-FR-14: a text that is not saved reaches the disk before the edits, and without that nothing is sent", async () => {
    const saveFile = vi.fn().mockResolvedValueOnce(false).mockResolvedValueOnce(true);
    configureDriftShell({ saveFile });
    await show(checkOf([old("a")]));
    await press("Update the HLD in 1 place");
    expect(await screen.findByRole("alert")).toHaveTextContent("could not be saved");
    expect(answers()).toEqual([]);
    await press("Update the HLD in 1 place");
    await waitFor(() => expect(answers()).toHaveLength(1));
    expect(saveFile).toHaveBeenLastCalledWith("docs/HLD.md");
  });

  it("DRV-FR-SHCD, DRF-FR-VBVF: a read that is older than the act brings no answered row back", async () => {
    await show(checkOf([...Array.from({ length: 10 }, (_, i) => old(`o${i + 1}`)), old("next")]));
    const before = core.check;
    let late: (check: DriftCheck) => void = () => {};
    const usual = invokeMock.getMockImplementation()!;
    let isHeld = true;
    invokeMock.mockImplementation((cmd: string, args: Record<string, unknown>) => {
      if (cmd !== "read_drift_check" || !isHeld) return usual(cmd, args);
      isHeld = false;
      return new Promise((resolve) => (late = resolve));
    });
    changed();
    await press("Update the HLD in 10 places");
    await waitFor(() => expect(screen.getAllByTestId("drift-row")).toHaveLength(1));
    late(before);
    await waitFor(() => expect(button("Update the HLD in 1 place")).toBeEnabled());
    expect(screen.getByTestId("drift-row")).toHaveTextContent("Statement next.");
  });

  it("DRV-FR-QITE: where each row moved, Continue goes on and answers nothing", async () => {
    await show(checkOf([old("a"), miss("m")]));
    await press("This is not right");
    await userEvent.click(await screen.findByRole("button", { name: "Continue" }));
    expect(await title("1 promise is not built")).toBeInTheDocument();
    expect(answers()).toEqual([]);
  });

  it("DRF-FR-FGMR, MBW-FR-RMCO: edits on a main branch ask first, and Cancel sends nothing", async () => {
    scriptedReads(mainGuard());
    await show(checkOf([old("a")]));
    await press("Update the HLD in 1 place");
    await waitFor(() => expect(currentMainBranchWrite()).not.toBeNull());
    settleMainBranchWrite(false);
    await waitFor(() => expect(button("Update the HLD in 1 place")).toBeEnabled());
    expect(answers()).toEqual([]);
  });
});

describe("Missing work", () => {
  it("DRV-FR-GNRR, DRV-FR-UKJH, DRF-FR-JBVR: the recommended choice is selected, and Continue sends the choice of each row", async () => {
    await show(checkOf([miss("m"), miss("n", { recommended: { answer: "built", reason: "Nobody asked for it." } }), miss("p", { recommended: null }), call("c")]));
    const choice = (id: string) => within(screen.getByRole("radiogroup", { name: `Statement ${id}.` }));
    expect(choice("m").getByRole("radio", { name: "Build" })).toBeChecked();
    expect(choice("n").getByRole("radio", { name: "Drop" })).toBeChecked();
    expect(choice("p").getByRole("radio", { name: "Later" })).toBeChecked();
    expect(screen.getByText("Nobody asked for it.")).toBeInTheDocument();
    expect(screen.getByText("1 to build, 1 to drop, 1 for later")).toBeInTheDocument();
    // The arrows change the choice, and the focus goes with it.
    choice("m").getByRole("radio", { name: "Build" }).focus();
    await userEvent.keyboard("{ArrowRight}");
    expect(choice("m").getByRole("radio", { name: "Drop" })).toBeChecked();
    expect(choice("m").getByRole("radio", { name: "Drop" })).toHaveFocus();

    await press("Continue");
    expect(answers()).toEqual([[
      { id: "m", answer: "built", basis: "basis m" },
      { id: "n", answer: "built", basis: "basis n" },
      { id: "p", answer: "later", basis: "basis p" },
    ]]);
    // What is left for later is not asked again, and its step has no mark.
    expect(await title("Question c?")).toBeInTheDocument();
    expect(button(/Missing work, 1 open/)).toBeInTheDocument();
    // DRV-FR-PFOO: the author opens the step again.
    await press(/Missing work/);
    expect(await title("1 promise is not built")).toBeInTheDocument();
    // DRV-FR-APTU: the core gets the decided ones alone, and each row is back.
    await press("Undo");
    expect(calls("undo_drift")).toEqual([{ checkId: "dc1", ids: ["m", "n"] }]);
    expect(await title("3 promises are not built")).toBeInTheDocument();
  });

  it("DRV-FR-ZLVO: the statement opens what each level says, with a link for each place", async () => {
    const openFile = vi.fn();
    configureFactoryShell({ openFile } as unknown as FactoryShellRoutes);
    await show(checkOf([miss("m")]));
    expect(screen.queryByTestId("drift-says")).toBeNull();
    await press("Statement m.");
    const says = screen.getByTestId("drift-says");
    expect(says).toHaveTextContent("HLDThe author merges by hand.FA-1 in HLD.md, line 12SpecificationSays nothing about it.Codeopen_pull_request();finish.rs, line 8");
    await press("FA-1 in HLD.md, line 12");
    await press("finish.rs, line 8");
    expect(openFile.mock.calls).toEqual([["docs/HLD.md"], ["src/finish.rs"]]);
    expect(takeHldRequest("docs/HLD.md")).toEqual({ featureId: "FA-1" });
  });
});

describe("Your call", () => {
  it("DRV-FR-JBEV, DRV-FR-ZRJK, DRV-FR-ZLVO, DRV-FR-XYVK: one question with its two answers, the reason of the agent, and the quotes behind one click", async () => {
    await show(checkOf([call("a", { recommended: { answer: "built", reason: "It is safe." } }), call("b", { question: `Must \`refund_rate\` ${"always ".repeat(12)}hold?` })]));
    expect(await title("Question a?")).toBeInTheDocument();
    expect(screen.getByText("Question 1 of 2")).toBeInTheDocument();
    expect(screen.getByText("I lean to “Drop it”. It is safe.")).toBeInTheDocument();
    expect(screen.queryByTestId("drift-says")).toBeNull();
    await press("Show what each one says");
    expect(screen.getByTestId("drift-says")).toBeInTheDocument();
    await press(/^Build it/);
    expect(answers()).toEqual([[{ id: "a", answer: "design", basis: "basis a" }]]);
    const next = await title(/^Must refund_rate always/);
    await waitFor(() => expect(next).toHaveFocus());
    // A long question is a paragraph, and a name between back quotes is code.
    expect(next).toHaveAttribute("data-long");
    expect(next.querySelector("code")).toHaveTextContent("refund_rate");
    expect(screen.getByText("Question 2 of 2")).toBeInTheDocument();
    expect(screen.queryByText(/I lean to/)).toBeNull();
    // DRV-FR-APTU: Undo asks the same question again.
    await press("Undo");
    expect(await title("Question a?")).toBeInTheDocument();
  });

  it("DRV-FR-BCEY, DRV-FR-APTU: Decide later goes on, and Both can stay takes a reason that can be empty", async () => {
    await show(checkOf([call("a"), call("b"), call("c")]));
    await press("Decide later");
    await title("Question b?");
    await press("Undo");
    // The difference is open in the core, so nothing is taken back there.
    await title("Question a?");
    expect(calls("undo_drift")).toEqual([]);
    await press("Both can stay…");
    await userEvent.keyboard("{Escape}");
    expect(button("Both can stay…")).toHaveFocus();
    await press("Both can stay…");
    await userEvent.type(screen.getByRole("textbox"), "Two teams");
    await press("Keep both");
    await title("Question b?");
    await press("Both can stay…");
    await press("Keep both");
    await title("Question c?");
    expect(answers().slice(1)).toEqual([[{ id: "a", answer: "keep", basis: "basis a", reason: "Two teams" }], [{ id: "b", answer: "keep", basis: "basis b" }]]);
  });
});

describe("the end", () => {
  it("DRV-FR-ZFRP, DRV-FR-APTU: only the author starts the plan, so the last answer can be taken back until then", async () => {
    await show(checkOf([old("o"), call("a")]));
    core.becomes = { a: "to_plan" };
    await press("Update the HLD in 1 place");
    await title("Question a?");
    expect(button("Old text, done")).toBeInTheDocument();
    await press(/^Build it/);
    const end = await title("Everything is decided");
    await waitFor(() => expect(end).toHaveFocus());
    expect(screen.getByText("The HLD is updated in 1 place, and 1 thing is left to build.")).toBeInTheDocument();
    await press("Undo");
    await title("Question a?");
    await press(/^Build it/);
    await title("Everything is decided");
    expect(calls("plan_drift_work")).toEqual([]);
    await press("Plan the work");
    expect(await title("Gerald plans the work")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Undo" })).toBeNull();
    expect(calls("plan_drift_work")).toEqual([{ checkId: "dc1" }]);
    // DRF-FR-CWCD: the turn ended with no proposal.
    core.change("a", { state: "to_plan" });
    changed();
    expect(await title("The work has no plan yet")).toBeInTheDocument();
    expect(calls("plan_drift_work")).toHaveLength(1);
    await press("Plan the work");
    await title("Gerald plans the work");
    expect(calls("plan_drift_work")).toHaveLength(2);
    // The proposal is there, so the page waits for nothing, wherever the author reads it.
    handlers.get("map-plan-proposals-changed")?.({ payload: { discussionId: "floor" } });
    expect(await title("The HLD is true again for what was checked")).toBeInTheDocument();
    expect(screen.getByText(/1 thing to build is in the proposal of Gerald\./)).toBeInTheDocument();
  });

  it("DRV-FR-VPAJ: the last step offers the plan also while it asks, and only where something waits in another step", async () => {
    await show(checkOf([miss("m", { recommended: null }), miss("n", { state: "to_plan" }), call("c"), call("d")]));
    await press("Continue");
    await title("Question c?");
    await press("Plan the work");
    expect(calls("plan_drift_work")).toHaveLength(1);
    cleanup();
    resetDriftChecksForTest();
    await show(checkOf([miss("n", { state: "to_plan" }), call("c"), call("d")]));
    expect(screen.queryByRole("button", { name: "Plan the work" })).toBeNull();
  });

  it("DRV-FR-VPAJ: with a difference for later, the last step offers the plan and starts none", async () => {
    await show(checkOf([miss("m"), miss("n", { recommended: null })]));
    core.becomes = { m: "to_plan" };
    await press("Continue");
    expect(await title("You left 1 for later")).toBeInTheDocument();
    expect(calls("plan_drift_work")).toEqual([]);
    await press("Plan the work");
    await waitFor(() => expect(calls("plan_drift_work")).toHaveLength(1));
  });

  it("DRV-FR-CFBP, DRV-FR-ZFRP: while the check works, the page shows what is found, and it offers the plan at the end", async () => {
    await show(checkOf([call("a")], { state: "running" }, [partOf("Merges"), partOf("Trust", { state: "waiting" })]));
    expect(screen.getByText("Comparing Trust now, part 2 of 2")).toBeInTheDocument();
    core.becomes = { a: "to_plan" };
    await press(/^Build it/);
    expect(await title("Nothing waits for you now")).toBeInTheDocument();
    for (const name of ["Plan the work", "Check the next part"]) expect(screen.queryByRole("button", { name })).toBeNull();
    core.check = checkOf(core.check.differences, {}, core.check.parts);
    changed();
    await title("Everything is decided");
    // DRV-FR-TJEM: the plan is the primary act, and the next part stands after it.
    const acts = within(screen.getByRole("contentinfo")).getAllByRole("button").map((b) => b.textContent);
    expect(acts).toEqual(["Undo", "Plan the work", "Check the next part"]);
    expect(button("Plan the work")).toHaveClass("btn--primary");
    expect(button("Check the next part")).not.toHaveClass("btn--primary");
  });

  it("DRV-FR-TJEM: Check the next part continues this check and opens the new one, also where one was started before", async () => {
    await show(checkOf([old("a", { state: "decided" })], {}, [partOf("Merges"), partOf("Trust", { state: "waiting" })]));
    expect(await title("The HLD is true again for what was checked")).toBeInTheDocument();
    expect(screen.getByText("1 of 2 parts is checked, and 1 is left.")).toBeInTheDocument();
    await press("Check the next part");
    await waitFor(() => expect(onShowCheck).toHaveBeenCalledWith("dc2"));
    expect(calls("start_drift_check")).toEqual([{ request: null, continues: "dc1" }]);
    // The agent can start it too, and no event tells this page.
    core.others = [{ ...core.check.summary, id: "dc7", continues: "dc1" }];
    await press("Check the next part");
    await waitFor(() => expect(onShowCheck).toHaveBeenLastCalledWith("dc7"));
    expect(calls("start_drift_check")).toHaveLength(1);
  });
});

describe("the other states", () => {
  it("DRV-FR-KMMA: a refused row stays open with its reason and its way out, and the others go on", async () => {
    await show(checkOf([old("a"), old("b"), miss("m")]));
    core.refuse = { b: { code: "proposal_pending", message: "" } };
    await press("Update the HLD in 2 places");
    expect(await screen.findByRole("alert")).toHaveTextContent("Other edits of this file wait for you");
    expect(screen.getAllByTestId("drift-row")).toHaveLength(1);
    expect(button(/^Statement b\./)).toHaveAttribute("aria-expanded", "true");
    await press("Open the edits");
    expect(onShowFile).toHaveBeenCalledWith("docs/HLD.md");
    await press("Update the HLD in 1 place");
    expect(await title("1 promise is not built")).toBeInTheDocument();
  });

  it("DRV-FR-KMMA: a difference that changed shows its new text, and the next answer names its new basis", async () => {
    await show(checkOf([call("a")]));
    core.refuse = { a: { code: "difference_changed", message: "" } };
    core.change("a", { statement: "The new statement.", basis: "new" });
    await press(/^Drop it/);
    expect(await screen.findByText("The new statement.")).toBeInTheDocument();
    expect(screen.getByRole("alert")).toHaveTextContent("This text changed after you read it.");
    await press(/^Drop it/);
    await waitFor(() => expect(answers()[1]).toEqual([{ id: "a", answer: "built", basis: "new" }]));
  });

  it("DRV-FR-KMMA: an act that fails as a whole keeps the question and says why", async () => {
    await show(checkOf([call("a")]));
    const usual = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation((cmd: string, args: Record<string, unknown>) => (cmd === "decide_drift" ? Promise.reject({ code: "io", message: "The disk is full." }) : usual(cmd, args)));
    await press("Decide later");
    expect(await screen.findByRole("alert")).toHaveTextContent("The disk is full.");
    await waitFor(() => expect(screen.getByRole("heading", { name: "Question a?" })).toHaveFocus());
  });

  it("DRV-FR-ZKWM: the open difference is the subject beside the composer, also after a message, and never over a choice of the author", async () => {
    const rerender = await show(checkOf([old("a"), old("b")]), 0);
    expect(readMessageSubject()).toMatchObject({ label: "Statement a.", quote: { from: "The difference a of the drift check dc1" } });
    await press(/^Statement b\./);
    expect(readMessageSubject()?.label).toBe("Statement b.");
    // The message went with its subject.
    setMessageSubject(null);
    rerender(1);
    await waitFor(() => expect(readMessageSubject()?.label).toBe("Statement b."));
    const own = { label: "HLD.md" };
    setMessageSubject(own);
    await press(/^Statement a\./);
    expect(readMessageSubject()).toBe(own);
    cleanup();
    expect(readMessageSubject()).toBe(own);
  });

  it("DRV-FR-KMMA, DRV-FR-APTU: a refused Undo says why, and the answer stands", async () => {
    await show(checkOf([call("a"), call("b")]));
    await press(/^Drop it/);
    await title("Question b?");
    core.refuse = { a: { code: "text_changed", message: "The HLD text changed." } };
    await press("Undo");
    expect(await screen.findByRole("alert")).toHaveTextContent("The HLD text changed.");
    expect(await title("Question b?")).toBeInTheDocument();
  });

  it("DRV-FR-EFCV, DRV-FR-ZFRP, DRV-FR-ZKWM, DRV-FR-TJEM: the tab shows the same page, names where the proposal comes, and goes on in the tab of the next check", async () => {
    const [openTab, close] = [vi.fn(), vi.fn()];
    configureFactoryShell({ openTab, close } as unknown as FactoryShellRoutes);
    core = driftCore(checkOf([call("a")], {}, [partOf("Merges"), partOf("Trust", { state: "waiting" })]));
    core.becomes = { a: "to_plan" };
    render(<FactoryTabSurface target={{ kind: "drift", checkId: "dc1" }} />);
    await title("Question a?");
    // No composer stands beside it.
    expect(readMessageSubject()).toBeNull();
    await press(/^Build it/);
    await userEvent.click(await screen.findByRole("button", { name: "Plan the work" }));
    expect(await screen.findByText(/The proposal comes in the conversation of the Dashboard\./)).toBeInTheDocument();
    await press("Check the next part");
    await waitFor(() => expect(openTab).toHaveBeenCalledWith({ kind: "drift", checkId: "dc2" }, "Drift"));
    expect(close).toHaveBeenCalledWith({ kind: "drift", checkId: "dc1" });
  });

  it("DRV-FR-NKHV: an act logs its counts and its outcome, with no text", async () => {
    await show(checkOf([call("a")]));
    await press("Both can stay…");
    await userEvent.type(screen.getByRole("textbox"), "A secret reason");
    await press("Keep both");
    await title("The HLD is true again for what was checked");
    await flushLogs();
    const logged = JSON.stringify(calls("append_log_records"));
    expect(logged).toContain('"keep":1');
    expect(logged).toContain('"applied":1');
    expect(logged).not.toMatch(/secret|Statement|Question a|merges by hand/);
  });
});
