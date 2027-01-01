/**
 * The implementation queue and all features on the Dashboard
 * (`IMQ-implementation-queue.md`, `AFT-all-features.md`). The rules of the rows
 * are in the model tests beside the views.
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

const logged = vi.hoisted(() => [] as unknown[][]);
vi.mock("../../logging", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../logging")>();
  return { ...actual, logInfo: (...args: Parameters<typeof actual.logInfo>) => (logged.push(args), actual.logInfo(...args)) };
});

import { EditSessionStore } from "../../state/editSessions";
import { configureFactoryShell, type FactoryShellRoutes } from "../../state/factoryTabs";
import { resetLayoutPreferencesCache } from "../../state/layoutPreferences";
import { ago, dashboardBackend, NOW, refuse, said, type DashboardBackend } from "../../test/dashboardFixtures";
import { factoryState, item } from "../../test/factoryFixtures";
import { visibleToasts } from "../../state/toasts";
import type { FactoryItem } from "../../types";
import { Dashboard } from "./index";

let backend: DashboardBackend;

beforeEach(() => {
  resetLayoutPreferencesCache();
  backend = dashboardBackend(invokeMock, listeners);
  logged.length = 0;
});
afterEach(cleanup);

const renderPage = () =>
  render(
    <Dashboard
      sessions={new EditSessionStore()}
      projectKey="/p"
      clock={() => NOW}
      onOpenFile={vi.fn()}
      onOpenRun={vi.fn()}
      onOpenRuns={vi.fn()}
      onShowDeliveryItem={vi.fn()}
    />,
  );
const side = () => screen.getByTestId("dashboard-side");
const press = (name: string | RegExp) => userEvent.click(within(side()).getByRole("button", { name }));

/** `t1` merged today, `x2` builds, and `t2` comes next. */
const working = () =>
  factoryState({
    items: factoryState().items.map((i): FactoryItem => {
      if (i.itemId === "t1") return { ...i, status: "merged" };
      if (i.itemId === "x2") return { ...i, latestRun: { runId: "r-x2", state: "running", pass: 2, phase: "work", proof: null } };
      return i;
    }),
  });

describe("the implementation queue", () => {
  it("IMQ-FR-YUPT, IMQ-FR-GWIV, IMQ-FR-QKIJ, IMQ-FR-KWXD, IMQ-FR-XEJP, IMQ-FR-NHUB, IMQ-FR-OCRV, IMQ-FR-FDOV, DSD-FR-NDVV: the agent shows it for a question of the author", async () => {
    backend.state = working();
    backend.brief = { changed: [{ itemId: "t1", before: "running", after: "merged", at: ago(30) }] };
    backend.answers.get_graduation_capacity = { limit: 3, inUse: 1, waitingForSlot: [] };
    backend.answers.pause_factory = { ...working(), paused: { reason: "author", at: ago(0) } };
    backend.comments = [said("me", "What is being built?", 5)];
    renderPage();
    await screen.findByText("What is being built?");
    expect(screen.queryByTestId("dashboard-side")).toBeNull();
    backend.comments = [...backend.comments, said("gerald", "One runs now.", 0, { attachments: [{ kind: "workQueue" }] })];
    backend.emit("discussion-changed", backend.thread());

    const queue = await screen.findByTestId("work-queue-side");
    expect(within(side()).getByRole("heading", { level: 2, name: "Work queue" })).toBeInTheDocument();
    await waitFor(() => expect(side()).toHaveTextContent("1 run · 1 next · $41.20"));
    const running = within(queue).getByRole("region", { name: "Running now" });
    expect(await within(running).findByText("1 of 3 slots")).toBeInTheDocument();
    expect(within(running).getByRole("button", { name: /Release defect/ })).toHaveTextContent("pass 2 · builds");
    expect(within(queue).getByRole("region", { name: "Next, in this order" })).toHaveTextContent("1Card form");
    expect(within(queue).queryByText("Tokenize")).toBeNull();
    await userEvent.click(await within(queue).findByRole("button", { name: "Merged today 1" }));
    expect(within(queue).getByRole("button", { name: /^Tokenize/ })).toBeInTheDocument();
    expect(backend.calls("get_factory_brief")).toContainEqual({ since: new Date(2026, 11, 26).toISOString() });

    await press("Pause new runs");
    expect(backend.calls("pause_factory")).toEqual([{ reason: "author" }]);
    await waitFor(() => expect(logged).toContainEqual([["frontend"], "new runs paused", { outcome: "done", from: "work queue" }]));
    backend.answers.resume_factory = working();
    await userEvent.click(await within(queue).findByRole("button", { name: "Resume new runs" }));
    expect(backend.calls("resume_factory")).toHaveLength(1);
    expect(await within(queue).findByRole("button", { name: "Pause new runs" })).toBeInTheDocument();

    await press("Waits for you, not in the queue 1 to approve · 1 failed · 1 asks you");
    expect(side()).toHaveTextContent("Waits for you");
    await press("Back");
    await press(/Card form/);
    expect(side()).toHaveAccessibleName("Card form");
    await press("Back");
    // The merged rows stay open, as the author left them.
    expect(within(await screen.findByTestId("work-queue-side")).getByRole("button", { name: /^Tokenize/ })).toBeInTheDocument();
  });

  it("IMQ-FR-YWSR, IMQ-FR-DQBT, IMQ-FR-EGYM: ten rows of next then the others, and a part that fails keeps the rest", async () => {
    const ids = Array.from({ length: 12 }, (_, n) => `n${n}`);
    backend.state = factoryState({ items: ids.map((id) => item(id, "task", { status: "ready" })), order: ids });
    backend.answers.get_graduation_capacity = refuse("io_failed", "The disk is full.");
    backend.layout = { factoryView: { side: { kind: "queue", id: null } } };
    renderPage();
    const queue = await screen.findByTestId("work-queue-side");
    expect(await within(queue).findByRole("alert")).toHaveTextContent("A part of the queue could not be read.");
    expect(queue).toHaveTextContent("Nothing runs now.");
    const next = within(queue).getByRole("region", { name: "Next, in this order" });
    await waitFor(() => expect(within(next).getAllByRole("listitem")).toHaveLength(10));
    expect(within(next).getAllByText("start it")[0]).toHaveAttribute("data-tone", "you");
    await press("2 more");
    expect(within(next).getAllByRole("listitem")).toHaveLength(12);
    expect(within(next).getByRole("button", { name: "Show fewer" })).toHaveFocus();
    delete backend.answers.get_graduation_capacity;
    await press("Try again");
    await waitFor(() => expect(within(queue).queryByRole("alert")).toBeNull());
    for (const [at, event] of ["factory-changed", "delivery-source-changed", "github-delivery-plan-changed", "graduation-run-changed"].entries()) {
      backend.answers.get_graduation_capacity = { limit: 9, inUse: at + 1, waitingForSlot: [] };
      backend.emit(event);
      expect(await within(queue).findByText(`${at + 1} of 9 slots`)).toBeInTheDocument();
    }
  });

  it("IMQ-FR-GWIV, IMQ-FR-QKIJ: an empty queue says so, has no row of waits or merged, and a refused pause changes nothing", async () => {
    backend.state = factoryState({ items: [], order: [] });
    backend.answers.pause_factory = refuse("io_failed", "The disk is full.");
    backend.layout = { factoryView: { side: { kind: "queue", id: null } } };
    renderPage();
    const queue = await screen.findByTestId("work-queue-side");
    expect(queue).toHaveTextContent(/Running now.*Nothing runs now\..*Next, in this order.*No approved work waits\..*Order comes from dependency edges/);
    expect(within(queue).queryByRole("button", { name: /^Waits for you|^Merged today/ })).toBeNull();
    await press("Pause new runs");
    await waitFor(() => expect(visibleToasts()).toHaveLength(1));
    expect(within(queue).getByRole("button", { name: "Pause new runs" })).toBeInTheDocument();
  });

  it("CMS-FR-ZTEP, PRL-FR-QDLA: the link of the comment and the Queue button open it, and the button closes it", async () => {
    backend.comments = [said("me", "What comes next?", 9), said("gerald", "See the queue.", 8, { attachments: [{ kind: "workQueue" }] })];
    renderPage();
    const link = await screen.findByRole("button", { name: "Work queue" });
    expect(screen.queryByTestId("dashboard-side")).toBeNull();
    await userEvent.click(link);
    expect(await screen.findByTestId("work-queue-side")).toHaveTextContent("Release defect");
    const button = await screen.findByTestId("line-queue");
    expect(button).toHaveAttribute("aria-pressed", "true");
    await userEvent.click(button);
    expect(screen.queryByTestId("dashboard-side")).toBeNull();
    await userEvent.click(button);
    expect(await screen.findByTestId("work-queue-side")).toBeInTheDocument();
  });
});

describe("the focus of the folded line", () => {
  beforeEach(() => {
    // jsdom has no layout: the whole line needs more than the row has.
    vi.spyOn(Element.prototype, "clientWidth", "get").mockReturnValue(800);
    vi.spyOn(Element.prototype, "scrollWidth", "get").mockReturnValue(2000);
  });
  afterEach(() => void vi.restoreAllMocks());

  it("PRL-FR-LNNO, DSD-FR-FXZT: a count keeps the focus while the side opens, and gets it again when the side closes", async () => {
    backend.answers.load_hld_gaps = { unplanned: ["FA-3"], changedSincePlanned: [] };
    // A page at rest, so the line is in its full form.
    renderPage();
    const count = () => screen.getByRole("button", { name: "1 part of the HLD with no plan" });
    await screen.findByRole("button", { name: "1 part of the HLD with no plan" });
    await screen.findByRole("button", { name: /^Beta/ });
    count().focus();
    await userEvent.keyboard("{Enter}");
    await screen.findByTestId("all-features");
    // The thin line does not show the count of the features with no plan.
    await waitFor(() => expect(screen.getByRole("toolbar", { name: "Project" })).toContainElement(document.activeElement as HTMLElement));
    await userEvent.click(within(side()).getByTestId("side-close"));
    await waitFor(() => expect(count()).toHaveFocus());
  });
});

describe("a project with no plan", () => {
  it("PRL-FR-QDLA: the line has no Queue button", async () => {
    backend.answers.get_delivery_source = () => ({ kind: "none", reason: "no_source" });
    renderPage();
    await screen.findByRole("button", { name: /^HLD/ });
    await waitFor(() => expect(backend.calls("get_delivery_source").length).toBeGreaterThan(0));
    expect(screen.queryByTestId("line-queue")).toBeNull();
  });
});

describe("all features", () => {
  it("AFT-FR-PTAK, AFT-FR-JWNE, AFT-FR-CUPL: the stored side shows the features of the line, and Back returns to them", async () => {
    backend.layout = { factoryView: { side: { kind: "features", id: null } } };
    backend.comments = [said("me", "Hello.", 1)];
    renderPage();
    const list = await screen.findByTestId("all-features");
    await waitFor(() => expect(side()).toHaveTextContent(/4 in 2 milestones/));
    await userEvent.click(await within(list).findByRole("button", { name: /^Card capture/ }));
    expect(screen.queryByTestId("all-features")).toBeNull();
    await press("Back");
    expect(await screen.findByTestId("all-features")).toBeInTheDocument();
  });

  it("AFT-FR-CUPL, AFT-FR-HMXZ, HPN-FR-VMLU: Back returns to the filter and the search, a feature with no plan opens its HLD file and the gaps, and Escape empties the search first", async () => {
    backend.answers.load_hld_gaps = { unplanned: ["FA-3"], changedSincePlanned: [] };
    backend.layout = { factoryView: { side: { kind: "features", id: null } } };
    backend.comments = [said("me", "Hello.", 1)];
    const openHldPanel = vi.fn();
    configureFactoryShell({ openHldPanel } as unknown as FactoryShellRoutes);
    renderPage();
    await screen.findByTestId("all-features");
    await waitFor(() => expect(side()).toHaveTextContent(/5 in 2 milestones/));
    await userEvent.click(within(side()).getByRole("radio", { name: /^All/ }));
    const find = () => within(side()).getByRole("searchbox", { name: "Find a feature" });
    await userEvent.type(find(), "FA-3");
    await press(/^FA-3/);
    expect(side()).toHaveAccessibleName("HLD.md");
    expect(openHldPanel).toHaveBeenCalledTimes(1);
    await press("Back");
    await screen.findByTestId("all-features");
    expect(find()).toHaveValue("FA-3");
    expect(within(side()).getByRole("radio", { name: /^All/ })).toBeChecked();
    await userEvent.type(find(), "{Escape}");
    expect(find()).toHaveValue("");
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByTestId("dashboard-side")).toBeNull();
  });
});
