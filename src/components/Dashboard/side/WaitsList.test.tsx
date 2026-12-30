/**
 * What waits for the author, in the side of the Dashboard (`INB-decision-inbox.md`).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

import { resetLogBufferForTest } from "../../../logging";
import { inboxItem, plan } from "../../../test/factoryFixtures";
import { ON_WORK, placesOf, TASK } from "../../../test/editDestinationFixtures";
import { resetEditDestinationsForTest } from "../../../state/editDestinations";
import { EditRedirectHost } from "../../EditRedirect";
import type { InboxItem } from "../../../types";
import { WaitsList } from "./WaitsList";

const now = new Date("2026-11-14T12:00:00.000Z");

function renderList(
  items: InboxItem[] | null,
  extra: { component?: string; keep?: (i: InboxItem) => boolean; error?: string } = {},
) {
  const onOpen = vi.fn();
  const onChanged = vi.fn();
  const props = {
    plan: plan(),
    component: extra.component ?? null,
    keep: extra.keep ?? (() => true),
    onOpen,
    onChanged,
    at: { discussionId: "talk" },
    now,
  };
  const state = (data: InboxItem[] | null) => ({
    data,
    error: extra.error ?? null,
    loading: data === null && !extra.error,
    stale: false,
  });
  const view = render(<WaitsList inbox={state(items)} {...props} />);
  const rerender = (next: InboxItem[]) => view.rerender(<WaitsList inbox={state(next)} {...props} />);
  return { onOpen, onChanged, rerender };
}

/** The ids of the items that the list opened, in order. */
const opened = (onOpen: ReturnType<typeof vi.fn>) => onOpen.mock.calls.map(([item]) => (item as InboxItem).id);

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
  resetEditDestinationsForTest();
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) =>
    cmd === "append_log_records" ? Promise.resolve() : Promise.reject(new Error(`unexpected command ${cmd}`)),
  );
});
afterEach(cleanup);

describe("the list of what waits", () => {
  it("INB-FR-OGRH, INB-FR-JHVC: the groups in order, the name of the list, and the key hints", () => {
    renderList(ROWS);
    expect(within(box()).getAllByRole("group").map((g) => g.getAttribute("aria-label"))).toEqual([
      "Blocks work",
      "Approvals",
      "Merges",
    ]);
    expect(box()).toHaveAccessibleName("Waits for you");
    expect(box().querySelector(".fac-keys")).toHaveTextContent("JK move · A open · R reject");
  });

  it("INB-FR-SIYJ, INB-FR-LRMQ, INB-FR-AFJU: a row shows badge, title, muted line, and its action", () => {
    renderList(ROWS);
    const q = screen.getByTestId("inbox-row-q");
    expect(within(q).getByText("question")).toHaveClass("badge", "badge--danger");
    expect(within(q).getByText("Which window?")).toBeInTheDocument();
    expect(within(q).getByText("FA-1, FA-2 · Tokenize · implementation agent · 4 min")).toBeInTheDocument();
    expect(within(q).getByRole("button", { name: "Answer" })).toBeInTheDocument();
    const f = screen.getByTestId("inbox-row-f");
    expect(within(f).getByText(/2 tasks wait/)).toBeInTheDocument();
    expect(within(f).getByRole("button", { name: "Decide" })).toBeInTheDocument();
    expect(within(screen.getByTestId("inbox-row-m")).getByText("merge")).toHaveClass("badge--accent");
    // INB-FR-PJWW: the title of a go row is its feature, so the line does not name it again.
    const a = screen.getByTestId("inbox-row-a");
    expect(within(a).getByText("go")).toHaveClass("badge--accent");
    expect(within(a).getByText("1 task to approve · 1 can start · 4 min")).toBeInTheDocument();
    expect(within(a).getByRole("button", { name: "Review and go" })).toBeInTheDocument();
    cleanup();
    // The rows of a plan proposal that are in no package have no Go.
    renderList([inboxItem("p", "go", { title: "A lone row", proposalRef: { kind: "plan", id: "p1" } })]);
    expect(screen.getByRole("button", { name: "Review" })).toBeInTheDocument();
  });

  it("INB-FR-MMGR: a row and its button each open the item once, and the row stays selected", async () => {
    const { onOpen } = renderList(ROWS);
    await userEvent.click(within(screen.getByTestId("inbox-row-q")).getByRole("button", { name: "Answer" }));
    expect(opened(onOpen)).toEqual(["q"]);
    await userEvent.click(within(screen.getByTestId("inbox-row-a")).getByText("Card capture"));
    expect(opened(onOpen)).toEqual(["q", "a"]);
    expect(selected()).toBe("inbox-row-a");
  });

  it("INB-FR-NGPZ: J and K move across groups and stop at the ends; A and Enter open the selected row", () => {
    const { onOpen } = renderList(ROWS);
    box().focus();
    fireEvent.keyDown(box(), { key: "a" });
    expect(onOpen).not.toHaveBeenCalled();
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
    fireEvent.keyDown(box(), { key: "Enter" });
    expect(opened(onOpen)).toEqual(["m", "m"]);
    expect(screen.getByTestId("inbox-row-m")).toHaveAttribute("aria-selected", "true");
  });

  it("INB-FR-NGPZ: the keys do nothing in a text field, or with a modifier", () => {
    renderList(ROWS);
    const input = document.createElement("input");
    box().appendChild(input);
    fireEvent.keyDown(input, { key: "j" });
    fireEvent.keyDown(box(), { key: "j", ctrlKey: true });
    fireEvent.keyDown(box(), { key: "j", metaKey: true });
    expect(selected()).toBeUndefined();
  });

  it("INB-FR-XWKE: a group of more than five shows five and N more, which shows the rest in place", async () => {
    const many = Array.from({ length: 7 }, (_, i) => inboxItem(`h${i}`, "hld_hunk", { title: `Hunk ${i}` }));
    renderList(many);
    expect(within(box()).getAllByText(/^Hunk /)).toHaveLength(5);
    await userEvent.click(screen.getByRole("button", { name: "2 more" }));
    expect(within(box()).getAllByText(/^Hunk /)).toHaveLength(7);
    expect(screen.queryByText(/more$/)).toBeNull();
  });

  it("INB-FR-XWKE: a group of exactly five shows no more line", () => {
    renderList(Array.from({ length: 5 }, (_, i) => inboxItem(`h${i}`, "hld_hunk", { title: `Hunk ${i}` })));
    expect(screen.queryByText(/more$/)).toBeNull();
  });

  it("INB-FR-VBTJ: the selected component filters the list, which names it and the count of the items that it hides", () => {
    renderList(ROWS, { component: "desktop", keep: (i) => i.id !== "q" });
    expect(within(box()).queryByText("Which window?")).toBeNull();
    expect(within(box()).getAllByRole("option")).toHaveLength(3);
    expect(box()).toHaveTextContent("Only desktop. 1 more item waits.");
    cleanup();
    renderList(ROWS);
    expect(box()).not.toHaveTextContent("Only");
  });

  it("INB-FR-CEOB: an empty inbox shows one line and stays visible", () => {
    renderList([]);
    expect(box()).toHaveTextContent("Nothing waits for you.");
  });

  it("INB-FR-KSJG: a selected row that stays keeps its selection, else the row at the same position", () => {
    const { rerender } = renderList(ROWS);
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
    renderList(ROWS);
    for (const row of ROWS) await userEvent.click(screen.getByTestId(`inbox-row-${row.id}`));
    const commands = invokeMock.mock.calls.map((c) => c[0]).filter((c) => c !== "append_log_records");
    expect(commands).toEqual([]);
  });

  it("INB-FR-NGPZ: the rows are options of one list box, in a group per heading, and the selected row is its active descendant in view", () => {
    const scrolled = vi.fn();
    const original = Element.prototype.scrollIntoView;
    Element.prototype.scrollIntoView = scrolled;
    try {
      renderList(ROWS);
      const list = within(box()).getByRole("listbox", { name: "Items that wait for you" });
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
      expect(within(row).getByRole("button", { name: "Decide" })).toHaveAttribute("tabindex", "-1");
    } finally {
      Element.prototype.scrollIntoView = original;
    }
  });

  it("INB-FR-XWKE, INB-FR-KSJG: a selected row that a refresh moves into the hidden part of its group shows the whole group", () => {
    const hunks = (ids: string[]) => ids.map((id) => inboxItem(id, "hld_hunk", { title: `Hunk ${id}` }));
    const { rerender } = renderList(hunks(["h0", "h1", "h2", "h3", "h4", "h5"]));
    for (let i = 0; i < 5; i += 1) fireEvent.keyDown(box(), { key: "j" });
    expect(selected()).toBe("inbox-row-h4");
    expect(screen.getByRole("button", { name: "1 more" })).toBeInTheDocument();
    rerender(hunks(["n0", "n1", "h0", "h1", "h2", "h3", "h4", "h5"]));
    expect(selected()).toBe("inbox-row-h4");
    expect(screen.getByTestId("inbox-row-h4")).toBeVisible();
    expect(screen.queryByText(/more$/)).toBeNull();
    expect(within(box()).getByRole("listbox")).toHaveAttribute("aria-activedescendant", screen.getByTestId("inbox-row-h4").id);
  });

  it("INB-FR-OYWQ, DIB-FR-OVFP: a merge row names the review verdict, the count of reviews, and the proof", () => {
    renderList([
      inboxItem("m1", "merge", { title: "Tokenize", reviewVerdict: "ready", reviewCount: 2, proofAttached: true }),
      inboxItem("m2", "merge", { title: "Card form", reviewVerdict: "revise", reviewCount: 1, proofAttached: false }),
      inboxItem("m3", "merge", { title: "Old backend" }),
    ]);
    expect(within(screen.getByTestId("inbox-row-m1")).getByText("review ready · 2 reviews · proof attached · 4 min")).toBeInTheDocument();
    expect(within(screen.getByTestId("inbox-row-m2")).getByText("review revise · 1 review · no proof · 4 min")).toBeInTheDocument();
    expect(within(screen.getByTestId("inbox-row-m3")).getByText("4 min")).toBeInTheDocument();
  });

  it("DSH-FR-18: a refused read shows the error in the list", () => {
    renderList(null, { error: "No project is open." });
    expect(within(box()).getByRole("alert")).toHaveTextContent("This list could not be read. No project is open.");
  });
});

describe("the list of what waits: a run question whose agent waits", () => {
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
    renderList([waiting("2026-11-14T12:25:00.000Z")]);
    const q = screen.getByTestId("inbox-row-q");
    const meta = q.querySelector(".fac-inbox__meta");
    expect(meta).toHaveTextContent("FA-1 · Tokenize · implementation agent · 4 min · agent waits · 25 min left");
    // The wait has a span of its own, so it stands out of the line.
    const wait = q.querySelector(".fac-inbox__meta-wait");
    expect(wait).toHaveTextContent(/^· agent waits · 25 min left$/);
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
    renderList([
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
    renderList([waiting(null)]);
    expect(screen.getByTestId("inbox-row-q")).not.toHaveTextContent("agent waits");
  });

  it("INB-FR-FBQS: only a run question shows the wait", () => {
    renderList([
      inboxItem("f", "failed_run", { title: "Review did not end", runId: "r2", liveUntil: "2026-11-14T12:25:00.000Z" }),
    ]);
    expect(screen.getByTestId("inbox-row-f")).not.toHaveTextContent("agent waits");
  });
});

describe("the list of what waits: recommendations", () => {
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
    const { rerender } = renderList(OFFERS);
    expect(screen.getByTestId("inbox-row-hh")).toHaveTextContent("Recommended: accept · The merge made it true.");
    expect(screen.getByTestId("inbox-row-fu")).toHaveTextContent("Recommended: dismiss · It exists already.");
    expect(screen.getByTestId("inbox-row-a")).not.toHaveTextContent("Recommended");
    expect(header()).toHaveTextContent("Accept 3 recommendations…");
    rerender(OFFERS.slice(0, 5));
    expect(header()).toBeNull();
  });

  it("INB-FR-FGTX, INB-FR-CCXN, INB-FR-EHLV: all rows are selected; Space clears one; Accept sends the rest with the answer shown, and the focus returns", async () => {
    answers([]);
    const { rerender } = renderList(OFFERS);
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

  it("INB-FR-BSWG: the row of an HLD hunk names its place; with none the dialog opens, and a cancel leaves that row and accepts the others", async () => {
    answers([]);
    const others = invokeMock.getMockImplementation()!;
    let place: typeof TASK | null = TASK;
    invokeMock.mockImplementation((cmd: string, args: never) => (cmd === "get_edit_destinations" ? Promise.resolve(placesOf(place, [TASK, ON_WORK])) : others(cmd, args)));
    const hunk = { ...OFFERS.find((i) => i.id === "hh")!, title: "docs/HLD.md", proposalRef: { kind: "prompt", id: "pp-1", discussionId: null } } as InboxItem;
    renderList([hunk, ...OFFERS.filter((i) => i.id !== "hh")]);
    render(<EditRedirectHost />);
    await userEvent.click(header()!);
    const list = screen.getByRole("dialog", { name: "Recommendations" });
    expect(await within(within(list).getByTestId("recommendation-hh")).findByText("Card form")).toBeInTheDocument();
    expect(within(list).getAllByTestId("edit-destination")).toHaveLength(1);
    await userEvent.keyboard("{Escape}");

    place = null;
    resetEditDestinationsForTest();
    await userEvent.click(header()!);
    await userEvent.click(screen.getByRole("button", { name: "Accept 3" }));
    const places = await screen.findByRole("dialog", { name: "Where does this edit go?" });
    await userEvent.click(within(places).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(accepted().flatMap((c) => c.items.map((i: { id: string }) => i.id))).toEqual(["qp", "fu"]));
    await waitFor(() => expect(screen.getAllByRole("checkbox")).toHaveLength(1));
    expect(screen.getByTestId("recommendation-hh")).toBeInTheDocument();
  });

  it("INB-FR-CCXN: a refused row stays with its reason, and the applied rows go", async () => {
    answers(["qp"]);
    renderList(OFFERS);
    await userEvent.click(header()!);
    const dialog = screen.getByRole("dialog", { name: "Recommendations" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Accept 3" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent("The plan changed");
    expect(within(dialog).getAllByRole("checkbox")).toHaveLength(1);
    expect(within(dialog).getByTestId("recommendation-qp")).toBeInTheDocument();
  });

  it("INB-FR-FGTX, INB-FR-EHLV: Open leaves the list and opens the row, Escape cancels, and a key of the list is no key of the inbox", async () => {
    const { onOpen } = renderList(OFFERS);
    await userEvent.click(header()!);
    await userEvent.click(screen.getByRole("button", { name: "Open Cache" }));
    expect(opened(onOpen)).toEqual(["fu"]);
    expect(screen.queryByRole("dialog")).toBeNull();
    await userEvent.click(header()!);
    fireEvent.keyDown(screen.getByRole("dialog"), { key: "j" });
    expect(selected()).toBeUndefined();
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(accepted()).toEqual([]);
  });
});

describe("a rejection in the list", () => {
  const row = (basis: string) =>
    inboxItem("n", "go", { title: "Node 26", itemId: "f1", reject: { archives: 1, shelves: 0, basis } });
  const rejected = () => invokeMock.mock.calls.filter((c) => c[0] === "reject_inbox_item").map((c) => c[1]);
  const answer = (refusal: { code: string; message: string } | null) =>
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "append_log_records") return Promise.resolve();
      if (cmd !== "reject_inbox_item") return Promise.reject(new Error(`unexpected command ${cmd}`));
      return refusal ? Promise.reject(refusal) : Promise.resolve(null);
    });

  it("INB-FR-QAGA, INB-FR-REOX: Reject opens the form under its row, and one call sends the reason", async () => {
    answer(null);
    const { onOpen, onChanged } = renderList([...ROWS, row("b1")]);
    // A run question has no rejection.
    expect(screen.getAllByRole("button", { name: "Reject…" })).toHaveLength(1);
    await userEvent.click(screen.getByRole("button", { name: "Reject…" }));
    expect(onOpen).not.toHaveBeenCalled();
    expect(screen.getByTestId("inbox-row-n").nextElementSibling).toBe(screen.getByTestId("reject-form"));
    // A letter in the field is no key of the list.
    await userEvent.type(screen.getByRole("textbox", { name: "Why?" }), "jar");
    expect(selected()).toBe("inbox-row-n");
    await userEvent.click(screen.getByRole("button", { name: "Reject" }));
    await waitFor(() => expect(screen.queryByTestId("reject-form")).toBeNull());
    expect(rejected()).toEqual([{ id: "n", basis: "b1", decidedAt: { discussionId: "talk", inboxId: "n", reason: "jar" } }]);
    expect(onChanged).toHaveBeenCalled();
    expect(screen.getByRole("listbox")).toHaveFocus();
  });

  it("INB-FR-QAGA, INB-FR-CEUV: R opens the form of a row that has one, and an empty reason is not sent", async () => {
    answer(null);
    renderList([ROWS[0], row("b1")]);
    box().focus();
    fireEvent.keyDown(box(), { key: "j" });
    fireEvent.keyDown(box(), { key: "r" });
    expect(screen.queryByTestId("reject-form")).toBeNull();
    fireEvent.keyDown(box(), { key: "j" });
    fireEvent.keyDown(box(), { key: "r" });
    await userEvent.click(screen.getByRole("button", { name: "Reject" }));
    await waitFor(() => expect(rejected()).toEqual([{ id: "n", basis: "b1", decidedAt: { discussionId: "talk", inboxId: "n" } }]));
  });

  it.each([
    ["before", true],
    ["after", false],
  ])("INB-FR-REOX: a refusal keeps the form with its text, and a changed item that the list reads %s it is decided as it is now", async (_, before) => {
    answer({ code: "item_changed", message: "This item changed after you read it. Look at it again." });
    const { onChanged, rerender } = renderList([row("b1")]);
    await userEvent.click(screen.getByRole("button", { name: "Reject…" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Why?" }), "Done.");
    // The list reads again on its own, and the author did not read that yet.
    if (before) rerender([row("b2")]);
    await userEvent.click(screen.getByRole("button", { name: "Reject" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("This item changed after you read it.");
    expect(onChanged).toHaveBeenCalled();
    expect(screen.getByRole("textbox", { name: "Why?" })).toHaveValue("Done.");
    if (!before) rerender([row("b2")]);
    answer(null);
    await userEvent.click(screen.getByRole("button", { name: "Reject" }));
    await waitFor(() => expect(rejected().map((c) => c.basis)).toEqual(["b1", "b2"]));
  });
});
