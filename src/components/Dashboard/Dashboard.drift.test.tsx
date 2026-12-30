/** The drift check on the Dashboard (`DRV-drift-review.md`): the ways to its page, and the proposal in its place. */
import { afterEach, beforeEach, expect, it, vi } from "vitest";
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

import { getDiscussionSession } from "../../state/discussionSession";
import { EditSessionStore } from "../../state/editSessions";
import { resetLayoutPreferencesCache } from "../../state/layoutPreferences";
import { dashboardBackend, NOW, refuse, said, THREAD_ID, type DashboardBackend } from "../../test/dashboardFixtures";
import { checkOf, differenceOf, driftCore } from "../../test/drift";
import { inboxItem } from "../../test/factoryFixtures";
import type { DriftDifference } from "../../types";
import { Dashboard } from "./index";

let backend: DashboardBackend;

beforeEach(() => {
  resetLayoutPreferencesCache();
  backend = dashboardBackend(invokeMock, listeners);
});
afterEach(cleanup);

function hold(...differences: DriftDifference[]) {
  const core = driftCore(checkOf(differences));
  for (const cmd of ["read_drift_check", "decide_drift", "plan_drift_work", "list_drift_checks"]) backend.answers[cmd] = (args: Record<string, unknown>) => core.answer(cmd, args);
  core.becomes = { a: "to_plan" };
  backend.comments = [said("me", "Is it still true?", 9), said("gerald", "I compare it.", 8, { attachments: [{ kind: "driftCheck", checkId: "dc1", request: "Is it still true?" }] } as never)];
}
const show = () =>
  render(
    <Dashboard sessions={new EditSessionStore()} projectKey="/p" clock={() => NOW} onOpenFile={vi.fn()} onOpenRun={vi.fn()} onOpenRuns={vi.fn()} onShowDeliveryItem={vi.fn()} />,
  );
const side = () => screen.findByTestId("dashboard-side");

it("DRV-FR-DZUI, PRL-FR-OGVE: Check for drift puts its text into the composer, and starts nothing", async () => {
  backend.comments = [said("me", "What is next?", 5), said("gerald", "Card form is next.", 4)];
  show();
  await screen.findByText("Card form is next.");
  await userEvent.click(screen.getByRole("button", { name: "Project controls" }));
  await userEvent.click(screen.getByRole("menuitem", { name: "Check for drift" }));
  expect(getDiscussionSession(THREAD_ID).body).toBe("Check for drift: ");
  await waitFor(() => expect(screen.getByPlaceholderText("Message Gerald")).toHaveFocus());
  expect(backend.calls("start_drift_check")).toEqual([]);
});

it("CMS-FR-DRQX, DRV-FR-EFCV, DRV-FR-ZFRP: the card of the message opens the page, and the proposal of the agent opens in its place", async () => {
  hold(differenceOf("a", "your_call"));
  show();
  await userEvent.click(await screen.findByRole("button", { name: "Start" }));
  const page = await side();
  expect(page).toHaveAttribute("data-kind", "drift");
  // DCC-FR-VZRU.
  expect(await screen.findByTestId("drift-shown")).toHaveTextContent("1 difference open at the right");
  const question = await within(page).findByRole("heading", { name: "Question a?" });
  await waitFor(() => expect(question).toHaveFocus());
  expect(within(page).getByRole("button", { name: "Open in a tab" })).toBeInTheDocument();
  expect(screen.getByPlaceholderText("Ask, or say what you want instead")).toBeInTheDocument();

  await userEvent.click(within(page).getByRole("button", { name: /^Build it/ }));
  await userEvent.click(await within(page).findByRole("button", { name: "Plan the work" }));
  await within(page).findByRole("heading", { name: "Gerald plans the work" });
  backend.comments = [...backend.comments, said("gerald", "The plan is ready.", 1, { attachments: [{ kind: "mapPlanProposal", proposalId: "pp-1" }] } as never)];
  backend.emit("discussion-changed", backend.thread());
  await waitFor(() => expect(screen.getByTestId("dashboard-side")).toHaveAttribute("data-kind", "proposal"));
});

it("INB-FR-VRUM: the row in what waits opens the page, and a check that is gone closes the side with one line", async () => {
  hold(differenceOf("a", "old_text"));
  backend.inbox = [inboxItem("drift:dc1", "drift", { title: "Is it still true?", proposalRef: { kind: "drift", id: "dc1" }, drift: { oldText: 1, missingWork: 0, missingTest: 0, yourCall: 0, small: 0, toPlan: 0 } })];
  show();
  await screen.findByTestId("card-drift");
  await userEvent.click(screen.getByRole("button", { name: "Project controls" }));
  await userEvent.click(await screen.findByRole("menuitem", { name: "Waits for you (1)" }));
  const row = await screen.findByTestId("inbox-row-drift:dc1");
  expect(row).toHaveTextContent("1 old text");
  await userEvent.click(row);
  await waitFor(() => expect(screen.getByTestId("dashboard-side")).toHaveAttribute("data-kind", "drift"));
  // DSD-FR-BRPV.
  backend.answers.read_drift_check = refuse("unknown_check");
  backend.emit("drift-changed", { checkId: "dc1", running: false, open: 0 });
  expect(await screen.findByText("This drift check is no longer in the project.")).toBeInTheDocument();
  expect(screen.queryByTestId("dashboard-side")).toBeNull();
});
