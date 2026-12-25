/**
 * The decision inbox (`INB-decision-inbox.md`).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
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
  inboxItem("a", "go", {
    title: "Card capture",
    itemId: "f1",
    itemIds: ["f1", "t1", "t2"],
    go: { scope: { kind: "feature", itemId: "f1" }, approves: ["f1", "t1"], starts: ["t2"], withoutTask: 0 },
  }),
  inboxItem("m", "merge", { title: "Tokenize", itemId: "t1", runId: "r3" }),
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
    ]);
    expect(box().querySelector(".dash-widget__count")).toHaveTextContent("4");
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
    // INB-FR-PJWW: the title of a go row is its feature, so the line does not name it again.
    const a = screen.getByTestId("inbox-row-a");
    expect(within(a).getByText("go")).toHaveClass("badge--accent");
    expect(within(a).getByText("1 change request to approve · 1 can start · 4 min")).toBeInTheDocument();
    expect(within(a).getByRole("button", { name: "Review and go" })).toBeInTheDocument();
    cleanup();
    // The rows of a plan proposal that are in no package have no Go.
    renderInbox([inboxItem("p", "go", { title: "A lone row", proposalRef: { kind: "plan", id: "p1" } })]);
    expect(screen.getByRole("button", { name: "Review" })).toBeInTheDocument();
  });

  it("INB-FR-MMGR: a row and its button each open its surface once", async () => {
    const { onRoute } = renderInbox(ROWS);
    await userEvent.click(within(screen.getByTestId("inbox-row-q")).getByRole("button", { name: "Answer" }));
    expect(onRoute).toHaveBeenCalledTimes(1);
    expect(onRoute).toHaveBeenLastCalledWith({ kind: "run", runId: "r1", view: "question" });
    await userEvent.click(within(screen.getByTestId("inbox-row-a")).getByText("Card capture"));
    expect(onRoute).toHaveBeenCalledTimes(2);
    expect(onRoute).toHaveBeenLastCalledWith({ kind: "go", scope: { kind: "feature", itemId: "f1" }, name: "Card capture" });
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
    expect(selected()).toBe("inbox-row-m");
    fireEvent.keyDown(box(), { key: "a" });
    expect(onRoute).toHaveBeenCalledTimes(1);
    fireEvent.keyDown(box(), { key: "Enter" });
    expect(onRoute).toHaveBeenCalledTimes(2);
    expect(screen.getByTestId("inbox-row-m")).toHaveAttribute("aria-selected", "true");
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
    expect(within(box()).queryByText("Card capture")).toBeNull();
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
      expect(within(list).getAllByRole("option")).toHaveLength(4);
      expect(within(list).getAllByRole("group")).toHaveLength(3);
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

describe("DecisionInbox — follow-ups", () => {
  it("INB-FR-XMNU, INB-FR-REIS: a follow-up opens the run tab of its run with the entry in view, and invokes no decision", async () => {
    const { onRoute } = renderInbox([
      inboxItem("fu", "follow_up", { title: "Move the window", runId: "r7", itemId: "t1", proposalRef: { kind: "follow_up", id: "f1" } }),
      inboxItem("f0", "follow_up", { runId: "r7", proposalRef: null }),
    ]);
    await userEvent.click(within(screen.getByTestId("inbox-row-fu")).getByRole("button", { name: "Review" }));
    expect(onRoute).toHaveBeenLastCalledWith({ kind: "run", runId: "r7", view: "run", entry: "follow_up:f1" });
    // A row whose reference names no entry opens the run tab with no entry.
    await userEvent.click(within(screen.getByTestId("inbox-row-f0")).getByRole("button", { name: "Review" }));
    expect(onRoute).toHaveBeenLastCalledWith({ kind: "run", runId: "r7", view: "run" });
    expect(invokeMock.mock.calls.map((c) => c[0]).filter((cmd) => cmd !== "append_log_records")).toEqual([]);
  });
});

describe("DecisionInbox — recommendations", () => {
  const accept = { answer: "accept", reason: "The merge made it true.", basis: "b1" } as const;
  const OFFERS = [
    ...ROWS,
    inboxItem("hh", "hld_hunk", { title: "docs/HLD.md", recommendation: accept }),
    inboxItem("qp", "queue_proposal", { title: "T8", recommendation: { answer: "accept", reason: "It moves one task.", basis: "b2" } }),
    inboxItem("fu", "follow_up", { title: "Cache", runId: "r7", recommendation: { answer: "dismiss", reason: "It exists already.", basis: "b3" } }),
  ];
  const header = () => screen.queryByRole("button", { name: /^Accept \d+ recommendations…$/ });
  const answers = (refused: string[]) =>
    invokeMock.mockImplementation((cmd: string, args: { items: { id: string }[] }) => {
      if (cmd === "append_log_records") return Promise.resolve();
      if (cmd === "get_branch_write_guard") return Promise.resolve({ branch: "work", isMain: false, isDefault: false, confirmed: false });
      if (cmd !== "accept_inbox_recommendations") return Promise.reject(new Error(`unexpected command ${cmd}`));
      return Promise.resolve(
        args.items.map(({ id }) =>
          refused.includes(id)
            ? { id, result: "refused", error: { code: "stale_plan", message: "The plan changed." } }
            : { id, result: "applied", error: null },
        ),
      );
    });
  const accepted = () => invokeMock.mock.calls.filter((c) => c[0] === "accept_inbox_recommendations").map((c) => c[1]);

  it("INB-FR-YOZS, INB-FR-FGTX: a row states its recommendation; the header offers the set from two rows on", () => {
    const { rerender } = renderInbox(OFFERS);
    expect(screen.getByTestId("inbox-row-hh")).toHaveTextContent("Recommended: accept · The merge made it true.");
    expect(screen.getByTestId("inbox-row-fu")).toHaveTextContent("Recommended: dismiss · It exists already.");
    expect(screen.getByTestId("inbox-row-a")).not.toHaveTextContent("Recommended");
    expect(header()).toHaveTextContent("Accept 3 recommendations…");
    rerender(OFFERS.slice(0, 5));
    expect(header()).toBeNull();
  });

  it("INB-FR-FGTX, INB-FR-CCXN, INB-FR-EHLV: all rows are selected; Space clears one; Accept sends the rest with the answer shown, and the focus returns", async () => {
    answers([]);
    const { rerender } = renderInbox(OFFERS);
    await userEvent.click(header()!);
    const dialog = screen.getByRole("dialog", { name: "Recommendations" });
    const boxes = within(dialog).getAllByRole("checkbox");
    expect(boxes).toHaveLength(3);
    for (const b of boxes) expect(b).toBeChecked();
    boxes[1].focus();
    await userEvent.keyboard(" ");
    expect(boxes[1]).not.toBeChecked();
    await userEvent.click(within(dialog).getByRole("button", { name: "Accept 2" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(accepted()).toEqual([{ items: [{ id: "hh", answer: "accept", basis: "b1" }, { id: "fu", answer: "dismiss", basis: "b3" }] }]);
    expect(header()).toHaveFocus();
    // The header action goes with the last recommendation, so the list takes the focus.
    await userEvent.click(header()!);
    rerender(ROWS);
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.getByRole("listbox")).toHaveFocus());
  });

  it("INB-FR-CCXN: a refused row stays with its reason, and the applied rows go", async () => {
    answers(["qp"]);
    renderInbox(OFFERS);
    await userEvent.click(header()!);
    const dialog = screen.getByRole("dialog", { name: "Recommendations" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Accept 3" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent("The plan changed");
    expect(within(dialog).getAllByRole("checkbox")).toHaveLength(1);
    expect(within(dialog).getByTestId("recommendation-qp")).toBeInTheDocument();
  });

  it("INB-FR-FGTX, INB-FR-EHLV: Open leaves the list for the surface of the row, Escape cancels, and a key of the list is no key of the inbox", async () => {
    const { onRoute } = renderInbox(OFFERS);
    await userEvent.click(header()!);
    await userEvent.click(screen.getByRole("button", { name: "Open Cache" }));
    expect(onRoute).toHaveBeenLastCalledWith({ kind: "run", runId: "r7", view: "run" });
    expect(screen.queryByRole("dialog")).toBeNull();
    await userEvent.click(header()!);
    fireEvent.keyDown(screen.getByRole("dialog"), { key: "j" });
    expect(selected()).toBeUndefined();
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(accepted()).toEqual([]);
  });
});
