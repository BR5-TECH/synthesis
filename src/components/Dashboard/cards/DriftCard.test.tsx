/** The card of a drift check (`DCC-decision-cards.md` DCC-FR-LSPZ to DCC-FR-MGIY). */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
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

import { dashboardBackend, refuse, type DashboardBackend } from "../../../test/dashboardFixtures";
import { checkOf, differenceOf, driftCore, partOf } from "../../../test/drift";
import { makeDriftRun, makeQueue } from "../../../test/graduationFixtures";
import type { DriftCheck } from "../../../types";
import type { CardHost } from "./DecisionCard";
import { DriftCard } from "./DriftCard";

let backend: DashboardBackend;
const onShow = vi.fn();
const onChanged = vi.fn();

beforeEach(() => {
  backend = dashboardBackend(invokeMock, listeners);
  onShow.mockClear();
  onChanged.mockClear();
});
afterEach(cleanup);

function show(check: DriftCheck, shownDrift: string | null = null) {
  const core = driftCore(check);
  for (const cmd of ["read_drift_check", "undo_drift", "start_drift_check", "list_drift_checks"]) backend.answers[cmd] = (args: Record<string, unknown>) => core.answer(cmd, args);
  return render(<DriftCard checkId="dc1" request="Is it still true?" host={{ onShow, onChanged, shownDrift } as unknown as CardHost} />);
}
const press = (name: string) => userEvent.click(screen.getByRole("button", { name }));
const decided = (id: string) => differenceOf(id, "old_text", { state: "decided", answer: "built", decidedAt: "2026-12-28T11:00:00Z" });

describe("while the check runs", () => {
  it("DCC-FR-LSPZ: it shows the request, the part, and the agent, and Stop ends the run", async () => {
    const run = makeDriftRun("run-1", "working", { liveTurn: { turnKind: "drift_check", backend: { kind: "cli", vendor: "codex" }, steerable: false } });
    backend.answers.list_graduation_queue = makeQueue([run]);
    backend.answers.discard_graduation_run = run;
    show(checkOf([], { state: "running" }, [partOf("Merges"), partOf("Trust", { state: "waiting" })]));
    const card = await screen.findByTestId("card-drift");
    expect(card).toHaveTextContent("Is the HLD still true about merges?");
    expect(card).toHaveTextContent("Comparing Trust now, part 2 of 2");
    // DCC-FR-RKJG.
    expect(card).toHaveTextContent("ComparesHLD and specifications with the code and the tests");
    await waitFor(() => expect(card).toHaveTextContent("AgentCodex"));
    await press("Stop");
    expect(backend.calls("discard_graduation_run")).toEqual([{ runId: "run-1" }]);
  });

  it("DCC-FR-RKJG: a check of the default agent has no run, so it names the agent and has no Stop", async () => {
    show(checkOf([], { state: "running", area: "design", runId: null }, [partOf("Trust", { state: "waiting" })]));
    const card = await screen.findByTestId("card-drift");
    expect(card).toHaveTextContent("ComparesHLD and features with the specificationsNowGerald compares Trust now, part 1 of 1");
    expect(screen.queryByRole("button")).toBeNull();
    expect(backend.calls("list_graduation_queue")).toEqual([]);
  });
});

describe("after the end", () => {
  it("DCC-FR-LSPZ, DCC-FR-VZRU: one row for each kind that has a difference, and Start opens the page", async () => {
    show(checkOf([differenceOf("a", "old_text"), differenceOf("b", "old_text"), differenceOf("c", "your_call"), differenceOf("d", "missing_work"), differenceOf("e", "missing_test"), differenceOf("f", "small")], { planned: 2 }));
    const card = await screen.findByTestId("card-drift");
    expect([...card.querySelectorAll("dl > div")].map((row) => row.textContent)).toEqual([
      "2 The HLD is behindYou decided something newer. Confirm it, and the text follows.",
      "2 Work is missingIt is promised, and it is not built. Build it, or drop it.",
      "1 Only you can sayNo decision explains the difference. Say which side is right.",
      "1 Small correctionsNone of them changes the HLD. Look through them, and take them together.",
    ]);
    expect(card).toHaveTextContent(/^HLD and specifications with the code and the tests/);
    expect(card).toHaveTextContent("2 more promises are in open tasks.");
    await press("Start");
    expect(onShow).toHaveBeenCalledWith({ kind: "drift", checkId: "dc1" });
  });

  it("DCC-FR-VZRU: while the page shows, the card is one line with no act", async () => {
    show(checkOf([differenceOf("a", "old_text")]), "dc1");
    expect(await screen.findByTestId("drift-shown")).toHaveTextContent("1 difference open at the right");
    expect(screen.queryByRole("button")).toBeNull();
  });

  it("DCC-FR-VZRU, DRF-FR-KNXC: a decided check is one line with its counts, and Undo opens what is not planned", async () => {
    show(checkOf([decided("a"), decided("b"), differenceOf("c", "missing_work", { state: "planned", answer: "design" })]));
    expect(await screen.findByTestId("drift-decided")).toHaveTextContent(/^3 differences decided, the HLD is updated in 2 placesUndo/);
    expect(screen.queryByRole("button", { name: "Check the next part" })).toBeNull();
    await press("Undo");
    expect(backend.calls("undo_drift")).toEqual([{ checkId: "dc1", ids: ["a", "b"] }]);
    expect(await screen.findByRole("button", { name: "Start" })).toBeInTheDocument();
    expect(onChanged).toHaveBeenCalled();
  });

  it("DCC-FR-VZRU, DRV-FR-TJEM: with parts left, it opens the check that continues it, also where another surface started that one", async () => {
    show(checkOf([decided("a")], {}, [partOf("Merges"), partOf("Trust", { state: "waiting" })]));
    backend.answers.list_drift_checks = { checks: [{ ...checkOf([]).summary, id: "dc7", continues: "dc1" }], specifications: [] };
    expect(await screen.findByText("1 of 2 parts is checked, and 1 is left.")).toBeInTheDocument();
    await press("Check the next part");
    await waitFor(() => expect(onShow).toHaveBeenCalledWith({ kind: "drift", checkId: "dc7" }));
    expect(backend.calls("start_drift_check")).toEqual([]);
  });

  it.each([
    ["found no difference", [partOf("Merges")], "The check found no difference."],
    ["compared nothing", [partOf("Merges", { state: "not_checked" })], "The check compared nothing."],
  ])("DCC-FR-MGIY: a check that %s says so in one line", async (_name, parts, words) => {
    show(checkOf([], {}, parts));
    expect(await screen.findByTestId("drift-nothing")).toHaveTextContent(words);
  });

  it("DCC-FR-MGIY, DRV-FR-PUZE: a check that found known differences alone leads to the check that holds them", async () => {
    show(checkOf([], { knownOpen: 2 }));
    const { summary } = checkOf([differenceOf("a", "your_call", { state: "to_plan" })]);
    backend.answers.list_drift_checks = { checks: [checkOf([]).summary, { ...checkOf([decided("a")]).summary, id: "dc5" }, { ...summary, id: "dc4" }], specifications: [] };
    expect(await screen.findByTestId("drift-nothing")).toHaveTextContent("Nothing new. 2 known differences are still open.");
    await press("Show them");
    await waitFor(() => expect(onShow).toHaveBeenCalledWith({ kind: "drift", checkId: "dc4" }));
  });

  const HALF = [partOf("Merges"), partOf("Trust", { state: "waiting" })];
  it("DCC-FR-NWSK: a paused check keeps its line with the reason, and Continue goes on in its run", async () => {
    const run = makeDriftRun("run-1", "interrupted", { interruption: { reason: "author_pause", at: "2026-12-28T10:20:00Z", detail: "" } });
    backend.answers.list_graduation_queue = makeQueue([run]);
    backend.answers.continue_graduation_run = run;
    show(checkOf([], { state: "stopped", end: null }, HALF));
    expect(await screen.findByText("The check stopped, because you paused it. 1 of 2 parts is checked, and 1 is left.")).toBeInTheDocument();
    // It is not at its end, so it does not say that it found nothing.
    expect(screen.getByTestId("drift-nothing")).toHaveTextContent(/^Is the HLD still true about merges\?\s*$/);
    await press("Continue");
    expect(backend.calls("continue_graduation_run")).toEqual([{ runId: "run-1" }]);
    expect(backend.calls("start_drift_check")).toEqual([]);
  });

  it("DCC-FR-NWSK: a check that was stopped before it had parts offers no act that the core refuses", async () => {
    backend.answers.list_graduation_queue = makeQueue([]);
    show(checkOf([], { state: "stopped", end: null }, []));
    expect(await screen.findByText("The check was stopped. Ask Gerald to start it again.")).toBeInTheDocument();
    for (const name of ["Continue", "Check the next part"]) expect(screen.queryByRole("button", { name })).toBeNull();
  });

  it("DCC-FR-NWSK, DCC-FR-LSPZ: a failed check with a missing test has its rows, its reason, and Check the next part", async () => {
    backend.answers.list_graduation_queue = makeQueue([makeDriftRun("run-1", "failed", { failure: { code: "x", message: "Three parts gave no answer.", retryable: false } })]);
    show(checkOf([differenceOf("a", "missing_test")], { state: "failed", end: null }, HALF));
    const card = await screen.findByTestId("card-drift");
    await waitFor(() => expect(card).toHaveTextContent("The check failed. Three parts gave no answer. 1 of 2 parts is checked, and 1 is left."));
    expect(card).toHaveTextContent("1 Work is missingSome behaviors have no test. Say if they need one.");
    expect(screen.getByRole("button", { name: "Start" })).toBeInTheDocument();
    await press("Check the next part");
    await waitFor(() => expect(backend.calls("start_drift_check")).toEqual([{ request: null, continues: "dc1" }]));
  });

  it("DCC-FR-XMTY: a check that the project keeps no more is one closed line", async () => {
    backend.answers.read_drift_check = refuse("unknown_check");
    render(<DriftCard checkId="dc1" request="Is it still true?" host={{ onShow, onChanged } as unknown as CardHost} />);
    expect(await screen.findByTestId("card-closed")).toHaveTextContent("Closed Is it still true?");
  });
});
