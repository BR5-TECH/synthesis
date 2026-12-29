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
    backend.answers.list_graduation_queue = makeQueue([run, makeDriftRun("run-2", "queued")]);
    backend.answers.discard_graduation_run = run;
    show(checkOf([], { state: "running" }, [partOf("Merges"), partOf("Trust", { state: "waiting" })]));
    const card = await screen.findByTestId("card-drift");
    expect(card).toHaveTextContent("Is the HLD still true about merges?");
    expect(card).toHaveTextContent("Comparing Trust now, part 2 of 2");
    await waitFor(() => expect(card).toHaveTextContent("AgentCodex"));
    expect(card).toHaveTextContent("This also stops 1 check that waits behind it.");
    await press("Stop");
    expect(backend.calls("discard_graduation_run")).toEqual([{ runId: "run-1" }]);
  });
});

describe("after the end", () => {
  it("DCC-FR-LSPZ, DCC-FR-VZRU: one row for each kind that has a difference, and Start opens the page", async () => {
    show(checkOf([differenceOf("a", "old_text"), differenceOf("b", "old_text"), differenceOf("c", "your_call")]));
    const card = await screen.findByTestId("card-drift");
    expect([...card.querySelectorAll("dl > div")].map((row) => row.textContent)).toEqual([
      "2 The HLD is behindYou decided something newer. Confirm it, and the text follows.",
      "1 Only you can sayNo decision explains the difference. Say which side is right.",
    ]);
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

  it("DCC-FR-MGIY: a check with no difference has no card", async () => {
    const { container } = show(checkOf([]));
    await waitFor(() => expect(container).toBeEmptyDOMElement());
  });

  it("DCC-FR-XMTY: a check that the project keeps no more is one closed line", async () => {
    backend.answers.read_drift_check = refuse("unknown_check");
    render(<DriftCard checkId="dc1" request="Is it still true?" host={{ onShow, onChanged } as unknown as CardHost} />);
    expect(await screen.findByTestId("card-closed")).toHaveTextContent("Closed Is it still true?");
  });
});
