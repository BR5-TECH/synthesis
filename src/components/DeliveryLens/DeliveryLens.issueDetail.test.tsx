/**
 * The detail read of the issue view of a GitHub plan: labels, milestone, and
 * sub-issues (`../../../specifications/ui/MIV-map-issue-view.md`
 * MIV-FR-EDKQ .. MIV-FR-TZKJ).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../../test/flowMocks")).invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../../test/flowMocks")).listen,
}));

import { resetLogBufferForTest } from "../../logging";
import { resetToasts } from "../../state/toasts";
import type { GithubPlanIssueRead } from "../../types/delivery";
import { callsOf } from "../../test/flowCanvasHarness";
import { clickItem, issueView } from "../../test/flowFixtures";
import { resetListeners } from "../../test/flowMocks";
import { item, plan } from "../../test/flowPlanFixtures";
import {
  claimsOf,
  clearLensStores,
  deliveryBackend,
  fileSource,
  githubAnswer,
  githubSource,
  issueFacts,
  issueRead,
  leafState,
  milestoneFacts,
  renderLens,
  settle,
  type DeliveryBackend,
} from "../../test/deliveryLensHarness";

const FLOW = "plans/release.flow";
const DOC = plan([
  item("m1", "milestone"),
  item("f1", "feature", { parentId: "m1" }),
  item("t1", "task", { parentId: "f1" }),
  item("t2", "task", { parentId: "f1" }),
]);
const trackerAt = (updatedAt: string) => [
  milestoneFacts("m1", 3),
  issueFacts("f1", 42, { updatedAt, labels: ["p1"] }),
  issueFacts("t1", 51, { status: "Done", state: "closed", closeReason: "completed" }),
  issueFacts("t2", 53),
];
const STATES = DOC.items.map((i) => leafState(i.id, "not_started"));

let b: DeliveryBackend;
let updatedAt: string;

beforeEach(() => {
  resetLogBufferForTest();
  resetToasts();
  resetListeners();
  updatedAt = "2026-11-01T00:00:00Z";
  b = deliveryBackend(DOC, githubAnswer(DOC, { tracker: trackerAt(updatedAt), states: STATES }));
  b.plan = () => githubAnswer(DOC, { tracker: trackerAt(updatedAt), states: STATES });
});

afterEach(() => {
  cleanup();
  clearLensStores();
});

async function openGithub() {
  const r = await renderLens({ source: async () => githubSource(), host: { claims: claimsOf() } });
  await screen.findByTestId("flow-item-t1");
  await settle();
  return r;
}

async function viewOf(id: string) {
  clickItem(id);
  const view = await screen.findByTestId("map-issue-view");
  await waitFor(() => expect(view).toHaveAttribute("data-item", id));
  return view;
}

/** A read that answers when the test says so. */
function deferred() {
  let resolve!: (read: GithubPlanIssueRead) => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<GithubPlanIssueRead>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

const reads = () => callsOf(b, "read_github_plan_issue").map((c) => c.number);

describe("the detail read (MIV-FR-EDKQ, MIV-FR-DFVC, MIV-FR-BCOP)", () => {
  it("MIV-FR-EDKQ: an issue reads its detail once when its view opens; a milestone reads nothing", async () => {
    await openGithub();
    await viewOf("f1");
    await waitFor(() => expect(reads()).toEqual([42]));
    await viewOf("m1");
    await viewOf("t1");
    await waitFor(() => expect(reads()).toEqual([42, 51]));
  });

  it("MIV-FR-EDKQ: an item of a file source reads nothing", async () => {
    await renderLens({ source: async () => fileSource(FLOW), host: { claims: claimsOf() } });
    await screen.findByTestId("flow-item-t1");
    await viewOf("t1");
    expect(within(issueView()).queryByTestId("miv-field-labels")).toBeNull();
    expect(within(issueView()).queryByTestId("miv-sub-issues")).toBeNull();
    expect(reads()).toEqual([]);
  });

  it("MIV-FR-EDKQ: a new updated_at of the item reads again, once; the same one does not", async () => {
    await openGithub();
    await viewOf("f1");
    await waitFor(() => expect(reads()).toHaveLength(1));
    const loads = callsOf(b, "load_github_delivery_plan").length;
    await userEvent.click(screen.getByRole("button", { name: "Refresh" }));
    await waitFor(() => expect(callsOf(b, "load_github_delivery_plan").length).toBeGreaterThan(loads));
    await settle();
    expect(reads()).toHaveLength(1);
    updatedAt = "2026-11-02T00:00:00Z";
    await userEvent.click(screen.getByRole("button", { name: "Refresh" }));
    await waitFor(() => expect(reads()).toHaveLength(2));
    await settle();
    expect(reads()).toEqual([42, 42]);
  });

  it("MIV-FR-EDKQ: an answer that is newer than the plan loads the plan again from the cache, once", async () => {
    b.issue = (n) => issueRead(n, { status: "Ready", updatedAt: "2026-11-09T00:00:00Z" });
    await openGithub();
    const loads = () => callsOf(b, "load_github_delivery_plan");
    const before = loads().length;
    await viewOf("t2");
    await waitFor(() => expect(loads()).toHaveLength(before + 1));
    expect(loads()[before]).toEqual({ refresh: false });
    await settle();
    expect(loads()).toHaveLength(before + 1);
  });

  it("MIV-FR-DFVC: the properties show the values of the plan while the read runs, and an older answer is discarded", async () => {
    const first = deferred();
    const second = deferred();
    b.issue = (n) => (n === 42 ? first.promise : second.promise);
    await openGithub();
    const view = await viewOf("f1");
    expect(within(view).getByTestId("miv-title")).toHaveTextContent("F1");
    expect(within(view).getByTestId("miv-field-labels")).toHaveTextContent("p1");
    expect(within(view).getByTestId("miv-sub-issues")).toHaveTextContent("Loading…");
    await viewOf("t2");
    second.resolve(issueRead(53, { subIssues: [77] }));
    await within(issueView()).findByRole("button", { name: "Open acme/payments#77 on GitHub" });
    first.resolve(issueRead(42, { subIssues: [51] }));
    await settle();
    expect(within(issueView()).queryByRole("button", { name: "Open #51 T1" })).toBeNull();
  });

  it.each([
    ["a stale answer shows its sub-issues", true],
    ["a refusal says that they could not be read", false],
  ])("MIV-FR-BCOP: %s", async (_, stale) => {
    b.issue = (n) =>
      stale
        ? issueRead(n, { subIssues: [51] }, { stale: true, error: { code: "github_unreachable", message: "x" }, readAt: "x" })
        : Promise.reject({ code: "tracker_item_not_found", message: "Not in the plan." });
    await openGithub();
    const view = await viewOf("f1");
    await waitFor(() =>
      expect(within(view).getByTestId("miv-sub-issues")).toHaveTextContent(stale ? "T1" : "Could not be read"),
    );
  });
});

describe("the sub-issues (MIV-FR-ZQAX, MIV-FR-TZKJ)", () => {
  it("MIV-FR-ZQAX: each plan sub-issue shows its chip, address, name, and status, and opens its view; another one opens on GitHub", async () => {
    b.issue = (n) => issueRead(n, { subIssues: [51, 77] });
    await openGithub();
    const view = await viewOf("f1");
    const subs = await within(view).findByTestId("miv-sub-issues");
    await waitFor(() => expect(subs.querySelector(".miv-count")).toHaveTextContent("2"));
    const own = within(subs).getByRole("button", { name: "Open #51 T1" });
    expect(within(own).getByTestId("flow-kind-chip")).toHaveTextContent("TSK");
    expect(within(own).getByTestId("flow-card-status")).toHaveTextContent("done");
    await userEvent.click(within(subs).getByRole("button", { name: "Open acme/payments#77 on GitHub" }));
    await waitFor(() =>
      expect(callsOf(b, "open_tracker_link").map((c) => c.url)).toEqual(["https://github.com/acme/payments/issues/77"]),
    );
    await userEvent.click(own);
    await waitFor(() => expect(issueView()).toHaveAttribute("data-item", "t1"));
  });

  it("MIV-FR-TZKJ: the section is absent where the answer holds no sub-issue, and for a milestone", async () => {
    b.issue = (n) => issueRead(n);
    await openGithub();
    const view = await viewOf("f1");
    await waitFor(() => expect(within(view).queryByTestId("miv-sub-issues")).toBeNull());
    const milestone = await viewOf("m1");
    expect(within(milestone).queryByTestId("miv-sub-issues")).toBeNull();
    expect(within(milestone).queryByTestId("miv-field-labels")).toBeNull();
  });
});
