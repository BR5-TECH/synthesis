/**
 * The decision inbox (`INB-decision-inbox.md`).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

import { DecisionInbox } from "./DecisionInbox";
import { resetLogBufferForTest } from "../../logging";
import { hldIndex, inboxItem, plan } from "../../test/factoryFixtures";
import type { InboxItem, InboxKind } from "../../types";

const now = new Date("2026-11-14T12:00:00.000Z");

function renderInbox(
  items: InboxItem[] | null,
  extra: { kindFilter?: InboxKind | null; keep?: (i: InboxItem) => boolean; error?: string } = {},
) {
  const onRoute = vi.fn();
  const onClear = vi.fn();
  const props = {
    index: hldIndex(),
    plan: plan(),
    kindFilter: extra.kindFilter ?? null,
    onClearKindFilter: onClear,
    keep: extra.keep ?? (() => true),
    onRoute,
    now,
  };
  const state = (data: InboxItem[] | null) => ({
    data,
    error: extra.error ?? null,
    loading: data === null && !extra.error,
    stale: false,
  });
  const view = render(<DecisionInbox inbox={state(items)} {...props} />);
  const rerender = (next: InboxItem[]) => view.rerender(<DecisionInbox inbox={state(next)} {...props} />);
  return { onRoute, onClear, rerender };
}

const box = () => screen.getByTestId("decision-inbox");
const selected = () => box().querySelector('[data-selected="true"]')?.getAttribute("data-testid");

const ROWS = [
  inboxItem("q", "run_question", {
    title: "Which window?",
    runId: "r1",
    itemId: "t1",
    featureIds: ["FA-1", "FA-2"],
    askedBy: "implementation agent",
  }),
  inboxItem("f", "failed_run", { title: "Review did not end", runId: "r2", waitingCount: 2 }),
  inboxItem("a", "feature", { title: "Features of Beta", itemId: "m1" }),
  inboxItem("m", "merge", { title: "Tokenize", itemId: "t1", runId: "r3" }),
  inboxItem("g", "hld_gaps", { title: "Gaps reminder" }),
];

beforeEach(() => {
  resetLogBufferForTest();
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) =>
    cmd === "append_log_records" ? Promise.resolve() : Promise.reject(new Error(`unexpected command ${cmd}`)),
  );
});
afterEach(cleanup);

describe("DecisionInbox", () => {
  it("INB-FR-OGRH, INB-FR-JHVC: groups in order, the header count, and the key hints", () => {
    renderInbox(ROWS);
    expect(within(box()).getAllByRole("group").map((g) => g.getAttribute("aria-label"))).toEqual([
      "Blocks work",
      "Approvals",
      "Merges",
      "Reminders",
    ]);
    expect(box().querySelector(".dash-widget__count")).toHaveTextContent("5");
    expect(box().querySelector(".fac-keys")).toHaveTextContent("JK move · A open");
  });

  it("INB-FR-SIYJ, INB-FR-LRMQ, INB-FR-AFJU: a row shows badge, title, muted line, and its action", () => {
    renderInbox(ROWS);
    const q = screen.getByTestId("inbox-row-q");
    expect(within(q).getByText("question")).toHaveClass("badge", "badge--danger");
    expect(within(q).getByText("Which window?")).toBeInTheDocument();
    expect(within(q).getByText("FA-1, FA-2 · Tokenize · implementation agent · 4 min")).toBeInTheDocument();
    expect(within(q).getByRole("button", { name: "Answer" })).toBeInTheDocument();
    const f = screen.getByTestId("inbox-row-f");
    expect(within(f).getByText(/2 tasks wait/)).toBeInTheDocument();
    expect(within(f).getByRole("button", { name: "Open" })).toBeInTheDocument();
    expect(within(screen.getByTestId("inbox-row-m")).getByText("merge")).toHaveClass("badge--accent");
    expect(within(screen.getByTestId("inbox-row-a")).getByText("features")).toHaveClass("badge");
  });

  it("INB-FR-MMGR: a row and its button each open its surface once", async () => {
    const { onRoute } = renderInbox(ROWS);
    await userEvent.click(within(screen.getByTestId("inbox-row-q")).getByRole("button", { name: "Answer" }));
    expect(onRoute).toHaveBeenCalledTimes(1);
    expect(onRoute).toHaveBeenLastCalledWith({ kind: "run", runId: "r1", view: "question" });
    await userEvent.click(within(screen.getByTestId("inbox-row-g")).getByText("Gaps reminder"));
    expect(onRoute).toHaveBeenCalledTimes(2);
    expect(onRoute).toHaveBeenLastCalledWith({ kind: "hld_file", path: "docs/HLD.md", gapFilter: true });
  });

  it("INB-FR-NGPZ: J and K move across groups and stop at the ends; A and Enter open the selected row", () => {
    const { onRoute } = renderInbox(ROWS);
    box().focus();
    fireEvent.keyDown(box(), { key: "a" });
    expect(onRoute).not.toHaveBeenCalled();
    fireEvent.keyDown(box(), { key: "j" });
    expect(selected()).toBe("inbox-row-q");
    fireEvent.keyDown(box(), { key: "j" });
    fireEvent.keyDown(box(), { key: "j" });
    expect(selected()).toBe("inbox-row-a");
    fireEvent.keyDown(box(), { key: "k" });
    expect(selected()).toBe("inbox-row-f");
    fireEvent.keyDown(box(), { key: "k" });
    fireEvent.keyDown(box(), { key: "k" });
    expect(selected()).toBe("inbox-row-q");
    for (let i = 0; i < 10; i += 1) fireEvent.keyDown(box(), { key: "j" });
    expect(selected()).toBe("inbox-row-g");
    fireEvent.keyDown(box(), { key: "a" });
    expect(onRoute).toHaveBeenCalledTimes(1);
    fireEvent.keyDown(box(), { key: "Enter" });
    expect(onRoute).toHaveBeenCalledTimes(2);
    expect(screen.getByTestId("inbox-row-g")).toHaveAttribute("aria-selected", "true");
  });

  it("INB-FR-NGPZ: the keys do nothing in a text field, or with a modifier", () => {
    renderInbox(ROWS);
    const input = document.createElement("input");
    box().appendChild(input);
    fireEvent.keyDown(input, { key: "j" });
    fireEvent.keyDown(box(), { key: "j", ctrlKey: true });
    fireEvent.keyDown(box(), { key: "j", metaKey: true });
    expect(selected()).toBeUndefined();
  });

  it("INB-FR-XWKE: a group of more than five shows five and N more, which shows the rest in place", async () => {
    const many = Array.from({ length: 7 }, (_, i) => inboxItem(`h${i}`, "hld_hunk", { title: `Hunk ${i}` }));
    renderInbox(many);
    expect(within(box()).getAllByText(/^Hunk /)).toHaveLength(5);
    await userEvent.click(screen.getByRole("button", { name: "2 more" }));
    expect(within(box()).getAllByText(/^Hunk /)).toHaveLength(7);
    expect(screen.queryByText(/more$/)).toBeNull();
  });

  it("INB-FR-XWKE: a group of exactly five shows no more line", () => {
    renderInbox(Array.from({ length: 5 }, (_, i) => inboxItem(`h${i}`, "hld_hunk", { title: `Hunk ${i}` })));
    expect(screen.queryByText(/more$/)).toBeNull();
  });

  it("INB-FR-VBTJ: a kind filter shows only that kind with a chip that clears it; the component filter applies", async () => {
    const { onClear } = renderInbox(ROWS, { kindFilter: "merge", keep: (i) => i.id !== "q" });
    expect(within(box()).getByText("Tokenize")).toBeInTheDocument();
    expect(within(box()).queryByText("Features of Beta")).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Clear the filter merge" }));
    expect(onClear).toHaveBeenCalled();
    cleanup();
    renderInbox(ROWS, { keep: (i) => i.id !== "q" });
    expect(within(box()).queryByText("Which window?")).toBeNull();
  });

  it("INB-FR-CEOB: an empty inbox shows one line and stays visible", () => {
    renderInbox([]);
    expect(box()).toHaveTextContent("Nothing waits for you.");
  });

  it("INB-FR-ZXGB, INB-FR-CEOB, INB-FR-VBTJ: a kind filter with no match while other items wait shows the single line No item of this kind waits.", () => {
    renderInbox(ROWS, { kindFilter: "cost_gate" });
    expect(box()).toHaveTextContent("No item of this kind waits.");
    expect(box()).not.toHaveTextContent("Nothing waits for you.");
  });

  it("INB-FR-KSJG: a selected row that stays keeps its selection, else the row at the same position", () => {
    const { rerender } = renderInbox(ROWS);
    box().focus();
    fireEvent.keyDown(box(), { key: "j" });
    fireEvent.keyDown(box(), { key: "j" });
    expect(selected()).toBe("inbox-row-f");
    rerender([inboxItem("new", "run_question", { title: "New" }), ...ROWS]);
    expect(selected()).toBe("inbox-row-f");
    rerender(ROWS.filter((r) => r.id !== "f"));
    // "f" stood at index 2 of the list before ([new, q, f, …]); index 2 now holds "m".
    expect(selected()).toBe("inbox-row-m");
  });

  it("INB-FR-REIS: activating each row invokes no decision operation", async () => {
    renderInbox(ROWS);
    for (const row of ROWS) await userEvent.click(screen.getByTestId(`inbox-row-${row.id}`));
    const commands = invokeMock.mock.calls.map((c) => c[0]).filter((c) => c !== "append_log_records");
    expect(commands).toEqual([]);
  });

  it("INB-FR-NGPZ: the rows are options of one list box, in a group per heading, and the selected row is its active descendant in view", () => {
    const scrolled = vi.fn();
    const original = Element.prototype.scrollIntoView;
    Element.prototype.scrollIntoView = scrolled;
    try {
      renderInbox(ROWS);
      const list = within(box()).getByRole("listbox", { name: "Decision inbox items" });
      expect(list).toHaveAttribute("tabindex", "0");
      expect(within(list).getAllByRole("option")).toHaveLength(5);
      expect(within(list).getAllByRole("group")).toHaveLength(4);
      expect(list).not.toHaveAttribute("aria-activedescendant");
      fireEvent.keyDown(list, { key: "j" });
      fireEvent.keyDown(list, { key: "j" });
      const row = screen.getByTestId("inbox-row-f");
      expect(row).toHaveAttribute("role", "option");
      expect(list).toHaveAttribute("aria-activedescendant", row.id);
      expect(screen.getByTestId("inbox-row-q")).toHaveAttribute("aria-selected", "false");
      expect(scrolled.mock.contexts[scrolled.mock.contexts.length - 1]).toBe(row);
      // The action button of a row takes no tab stop: the list box holds the focus.
      expect(within(row).getByRole("button", { name: "Open" })).toHaveAttribute("tabindex", "-1");
    } finally {
      Element.prototype.scrollIntoView = original;
    }
  });

  it("INB-FR-XWKE, INB-FR-KSJG: a selected row that a refresh moves into the hidden part of its group shows the whole group", () => {
    const hunks = (ids: string[]) => ids.map((id) => inboxItem(id, "hld_hunk", { title: `Hunk ${id}` }));
    const { rerender } = renderInbox(hunks(["h0", "h1", "h2", "h3", "h4", "h5"]));
    for (let i = 0; i < 5; i += 1) fireEvent.keyDown(box(), { key: "j" });
    expect(selected()).toBe("inbox-row-h4");
    expect(screen.getByRole("button", { name: "1 more" })).toBeInTheDocument();
    rerender(hunks(["n0", "n1", "h0", "h1", "h2", "h3", "h4", "h5"]));
    expect(selected()).toBe("inbox-row-h4");
    expect(screen.getByTestId("inbox-row-h4")).toBeVisible();
    expect(screen.queryByText(/more$/)).toBeNull();
    expect(within(box()).getByRole("listbox")).toHaveAttribute("aria-activedescendant", screen.getByTestId("inbox-row-h4").id);
  });

  it("INB-FR-OYWQ, DIB-FR-OVFP, INB-FR-SIYJ: a merge row names the review verdict, the count of reviews, and the proof", () => {
    renderInbox([
      inboxItem("m1", "merge", { title: "Tokenize", reviewVerdict: "ready", reviewCount: 2, proofAttached: true }),
      inboxItem("m2", "merge", { title: "Card form", reviewVerdict: "revise", reviewCount: 1, proofAttached: false }),
      inboxItem("m3", "merge", { title: "Old backend" }),
    ]);
    expect(within(screen.getByTestId("inbox-row-m1")).getByText("review ready · 2 reviews · proof attached · 4 min")).toBeInTheDocument();
    expect(within(screen.getByTestId("inbox-row-m2")).getByText("review revise · 1 review · no proof · 4 min")).toBeInTheDocument();
    expect(within(screen.getByTestId("inbox-row-m3")).getByText("4 min")).toBeInTheDocument();
  });

  it("RMP-FR-VHAE, INB-FR-MMGR: features of a milestone that are in the plan open the full feature view; a plan proposal opens the roadmap proposal", async () => {
    const { onRoute } = renderInbox([
      inboxItem("fm", "feature", { title: "Features of Beta", itemId: "m1", itemIds: ["f1", "f2"] }),
      inboxItem("fp", "feature", { title: "Proposal", proposalRef: { kind: "plan", id: "p1" } }),
    ]);
    await userEvent.click(screen.getByTestId("inbox-row-fm"));
    expect(onRoute).toHaveBeenLastCalledWith({ kind: "plan_feature", itemId: "f1" });
    await userEvent.click(screen.getByTestId("inbox-row-fp"));
    expect(onRoute).toHaveBeenLastCalledWith({ kind: "roadmap_proposal", itemId: null });
  });

  it("DSH-FR-18: a refused read shows the error in the inbox", () => {
    renderInbox(null, { error: "No project is open." });
    expect(within(box()).getByRole("alert")).toHaveTextContent("The decision inbox could not be read. No project is open.");
  });
});

describe("DecisionInbox — a run question whose agent waits", () => {
  // INB-FR-FBQS: the clock is fake, so no count depends on how fast the test runs.
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["Date", "setTimeout", "clearTimeout"] });
    vi.setSystemTime(now);
  });
  afterEach(() => {
    cleanup();
    vi.useRealTimers();
  });

  const waiting = (liveUntil: string | null) =>
    inboxItem("q", "run_question", {
      title: "Which window?",
      runId: "r1",
      itemId: "t1",
      featureIds: ["FA-1"],
      askedBy: "implementation agent",
      liveUntil,
    });

  it("INB-FR-FBQS, DIB-FR-VRDP: the muted line adds the minutes the agent waits, updated each minute", () => {
    renderInbox([waiting("2026-11-14T12:25:00.000Z")]);
    const q = screen.getByTestId("inbox-row-q");
    const meta = q.querySelector(".fac-inbox__meta");
    expect(meta).toHaveTextContent("FA-1 · Tokenize · implementation agent · 4 min · agent waits · 25 min left");
    // The wait has a span of its own, so the line is cut before it and never in it.
    const wait = q.querySelector(".fac-inbox__meta-wait");
    expect(wait).toHaveTextContent(/^· agent waits · 25 min left$/);
    expect(q.querySelector(".fac-inbox__meta-text")).not.toHaveTextContent("agent waits");
    act(() => {
      vi.advanceTimersByTime(60_000);
    });
    expect(q.querySelector(".fac-inbox__meta-wait")).toHaveTextContent(/agent waits · 24 min left$/);
    act(() => {
      vi.advanceTimersByTime(24 * 60_000);
    });
    // The wait ended, so the line no longer says that the agent waits.
    expect(q).not.toHaveTextContent("agent waits");
  });

  it("INB-FR-FBQS: two waiting agents each count their own minutes", () => {
    renderInbox([
      { ...waiting("2026-11-14T12:25:30.000Z"), id: "q1" },
      { ...waiting("2026-11-14T12:10:00.000Z"), id: "q2" },
    ]);
    const q1 = screen.getByTestId("inbox-row-q1");
    const q2 = screen.getByTestId("inbox-row-q2");
    expect(q1).toHaveTextContent("agent waits · 26 min left");
    expect(q2).toHaveTextContent("agent waits · 10 min left");
    act(() => {
      vi.advanceTimersByTime(30_000);
    });
    expect(q1).toHaveTextContent("agent waits · 25 min left");
    expect(q2).toHaveTextContent("agent waits · 10 min left");
    act(() => {
      vi.advanceTimersByTime(30_000);
    });
    expect(q1).toHaveTextContent("agent waits · 25 min left");
    expect(q2).toHaveTextContent("agent waits · 9 min left");
  });

  it("INB-FR-FBQS: a run question whose agent does not wait shows no wait", () => {
    renderInbox([waiting(null)]);
    expect(screen.getByTestId("inbox-row-q")).not.toHaveTextContent("agent waits");
  });

  it("INB-FR-FBQS: only a run question shows the wait", () => {
    renderInbox([
      inboxItem("f", "failed_run", { title: "Review did not end", runId: "r2", liveUntil: "2026-11-14T12:25:00.000Z" }),
    ]);
    expect(screen.getByTestId("inbox-row-f")).not.toHaveTextContent("agent waits");
  });
});

describe("DecisionInbox — change requests with no task", () => {
  it("INB-FR-PJWW, INB-FR-LRMQ, INB-FR-AFJU: a waiting change set names its feature once, with its count, and Review opens the change request tab", async () => {
    const { onRoute } = renderInbox([
      inboxItem("cs", "change_set", { title: "Card capture", itemId: "f1", featureIds: ["FA-1"], waitingCount: 2 }),
    ]);
    const row = screen.getByTestId("inbox-row-cs");
    expect(row).toHaveTextContent("Card capture: 2 change requests have no task yet");
    expect(row.textContent!.match(/Card capture/g)).toHaveLength(1);
    expect(row).not.toHaveTextContent("tasks wait");
    expect(within(row).getByText("no task yet")).toHaveClass("badge");
    await userEvent.click(within(row).getByRole("button", { name: "Review" }));
    expect(onRoute).toHaveBeenLastCalledWith({ kind: "change_request", itemId: "f1" });
  });
});

describe("DecisionInbox — follow-ups and agent notes", () => {
  const ITEMS = [
    inboxItem("fq", "run_question", { title: "Which window?", runId: "r1" }),
    inboxItem("fu", "follow_up", {
      title: "Move the window to the store",
      runId: "r7",
      itemId: "t1",
      proposalRef: { kind: "follow_up", id: "f1" },
    }),
    inboxItem("no", "agent_note", {
      title: "The tests skip the leap-second case.",
      runId: "r7",
      itemId: "t1",
      proposalRef: { kind: "note", id: "n2" },
    }),
  ];

  it("INB-FR-OGRH: a follow-up stands under Approvals and an agent note under Reminders, in the order of the answer", () => {
    renderInbox(ITEMS);
    const groups = within(box()).getAllByRole("group");
    expect(groups.map((g) => g.getAttribute("aria-label"))).toEqual(["Blocks work", "Approvals", "Reminders"]);
    expect(within(groups[1]).getByTestId("inbox-row-fu")).toBeInTheDocument();
    expect(within(groups[2]).getByTestId("inbox-row-no")).toBeInTheDocument();
  });

  it("INB-FR-LRMQ, INB-FR-AFJU: a follow-up shows the neutral badge follow-up and Review; an agent note shows note in the warning tone and Open", () => {
    renderInbox(ITEMS);
    const fu = screen.getByTestId("inbox-row-fu");
    const fuBadge = within(fu).getByText("follow-up");
    expect(fuBadge).toHaveClass("badge");
    expect(fuBadge.className).not.toMatch(/badge--/);
    expect(within(fu).getByRole("button", { name: "Review" })).toBeInTheDocument();
    const no = screen.getByTestId("inbox-row-no");
    expect(within(no).getByText("note")).toHaveClass("badge", "badge--warn");
    expect(within(no).getByRole("button", { name: "Open" })).toBeInTheDocument();
  });

  it("INB-FR-XMNU, INB-FR-REIS: both open the run tab of their run with the entry in view, and invoke no decision", async () => {
    const { onRoute } = renderInbox(ITEMS);
    await userEvent.click(within(screen.getByTestId("inbox-row-fu")).getByRole("button", { name: "Review" }));
    expect(onRoute).toHaveBeenLastCalledWith({ kind: "run", runId: "r7", view: "run", entry: "follow_up:f1" });
    await userEvent.click(within(screen.getByTestId("inbox-row-no")).getByRole("button", { name: "Open" }));
    expect(onRoute).toHaveBeenLastCalledWith({ kind: "run", runId: "r7", view: "run", entry: "note:n2" });
    expect(invokeMock.mock.calls.map((c) => c[0]).filter((cmd) => cmd !== "append_log_records")).toEqual([]);
  });

  it("INB-FR-XMNU: a row whose reference names no entry of its kind opens the run tab with no entry", async () => {
    const { onRoute } = renderInbox([
      inboxItem("fu", "follow_up", { runId: "r7", proposalRef: null }),
      inboxItem("no", "agent_note", { runId: "r7", proposalRef: { kind: "follow_up", id: "f1" } }),
    ]);
    await userEvent.click(within(screen.getByTestId("inbox-row-fu")).getByRole("button", { name: "Review" }));
    expect(onRoute).toHaveBeenLastCalledWith({ kind: "run", runId: "r7", view: "run" });
    await userEvent.click(within(screen.getByTestId("inbox-row-no")).getByRole("button", { name: "Open" }));
    expect(onRoute).toHaveBeenLastCalledWith({ kind: "run", runId: "r7", view: "run" });
  });
});
