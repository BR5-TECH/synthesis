/** The page of a follow-up of a run (`DPR-dashboard-proposal-review.md` DPR-FR-OZTN, DPR-FR-LKQE). */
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

import { resetFollowUpReadForTest } from "../../../state/graduation/followUpRead";
import { resetProposalActsForTest } from "../../../state/mapPlan/proposalActs";
import { dashboardBackend, THREAD_ID, type DashboardBackend } from "../../../test/dashboardFixtures";
import { factoryState, item, plan } from "../../../test/factoryFixtures";
import type { FactoryState } from "../../../types";
import { FollowUpPage } from "./FollowUpPage";

let backend: DashboardBackend;
const AT = { discussionId: THREAD_ID, inboxId: "i4" };
const ORIGIN = item("t4", "task", { runs: ["r4"], status: "running" });
const run = (entry: Record<string, unknown>) => ({
  id: "r4",
  input: { draftName: "Card form" },
  followUps: [{ id: "f1", kind: "defect", title: "Move the window", description: "Move it to the store.", revision: 2, reason: "Out of scope.", state: "proposed", ...entry }],
});
function show(entry: Record<string, unknown>, state: FactoryState | null) {
  backend.answers.get_graduation_run = run(entry);
  return render(
    <FollowUpPage runId="r4" followUpId="f1" factory={state} plan={state && plan()} at={AT} onDecided={vi.fn()} onDiscuss={vi.fn()} onOpen={vi.fn()} onOpenRun={vi.fn()} />,
  );
}
const names = () => screen.getAllByRole("button").map((b) => b.textContent);
const accepted = { state: "accepted", draftId: "d-9" };
const task = (over: Parameters<typeof item>[2]) => item("t9", "task", { taskText: { kind: "task", taskId: "d-9" }, ...over });

beforeEach(() => {
  backend = dashboardBackend(invokeMock, listeners);
  resetProposalActsForTest();
  resetFollowUpReadForTest();
});
afterEach(cleanup);

describe("the page of a follow-up", () => {
  it("DPR-FR-OZTN, DPR-FR-LKQE, RNF-FR-PXHC: it shows the text, says when the task starts, and sends the revision that shows", async () => {
    show({}, factoryState({ items: [ORIGIN] }));
    expect(await screen.findByText("Move it to the store.")).toBeInTheDocument();
    expect(screen.getByTestId("follow-up-page")).toHaveTextContent(/Go adds the task to the plan, approves it, and starts it after .+ merges\./);
    expect(names()).not.toContain("Edit");
    backend.answers.decide_follow_up = () => Promise.reject("follow_up_changed");
    await userEvent.click(screen.getByRole("button", { name: "Add to the plan only" }));
    expect(backend.calls("decide_follow_up")).toEqual([{ runId: "r4", followUpId: "f1", decision: "plan", revision: 2, decidedAt: AT }]);
    expect(await screen.findByRole("alert")).toHaveTextContent("The text of the follow-up changed while you read it. Read it again.");
    expect(screen.getByRole("button", { name: "Go" })).toBeEnabled();
  });

  it("DPR-FR-OZTN: a text that the agent changes shows with marks", async () => {
    show({}, factoryState({ items: [ORIGIN] }));
    await screen.findByText("Move it to the store.");
    backend.answers.get_graduation_run = run({ description: "Move it to the cache.", revision: 3 });
    backend.emit("graduation-run-changed", { runId: "r4" });
    await waitFor(() => expect(document.querySelector("ins")).toHaveTextContent("cache"));
    expect(screen.getByText(/The agent changed the text/)).toBeInTheDocument();
  });

  it.each([
    ["while the plan is not read", {}, null, "Go", false],
    ["in a run of no feature", {}, factoryState({ items: [] }), "Create task", true],
    ["accepted, and not in the plan", accepted, factoryState({ items: [ORIGIN], unpublished: [{ featureId: "f1", taskId: "d-9", after: [], itemId: null }] }), "Go", true],
    ["in the plan, and not approved", accepted, factoryState({ items: [ORIGIN, task({ approval: "proposed", status: "not_approved" })], unpublished: [] }), "Go", true],
    ["in work", accepted, factoryState({ items: [ORIGIN, task({ status: "waiting" })], unpublished: [] }), null, false],
  ])("DPR-FR-LKQE, RNF-FR-CZLT: %s", async (_, entry, state, primary, enabled) => {
    show(entry, state as FactoryState | null);
    await screen.findByTestId("follow-up-page");
    const button = screen.queryByTestId("follow-up-primary");
    expect(button?.textContent ?? null).toBe(primary);
    if (button) expect((button as HTMLButtonElement).disabled).toBe(!enabled);
    if (entry === accepted) expect(names()).not.toContain("Dismiss…");
  });

  it("DPR-FR-LKQE, DCC-FR-FMRI: Dismiss asks why, and the reason goes with the decision", async () => {
    show({}, factoryState({ items: [ORIGIN] }));
    await userEvent.click(await screen.findByRole("button", { name: "Dismiss…" }));
    expect(backend.calls("decide_follow_up")).toEqual([]);
    await userEvent.type(screen.getByRole("textbox", { name: "Why?" }), "We have a cache.");
    await userEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(backend.calls("decide_follow_up")).toMatchObject([{ decision: "dismiss", decidedAt: { ...AT, reason: "We have a cache." } }]);
  });
});
