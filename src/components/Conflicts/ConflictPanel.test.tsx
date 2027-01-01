import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import type { Conflict, ConflictDecision, ConflictList } from "../../types";

let list: ConflictList;
let logged: string[] = [];
let saveFails = false;
let calls: { cmd: string; args: Record<string, unknown> }[] = [];
/** What the next answer of `decide` renews or refuses. */
let next: { renewed: string[]; refused: { id: string; reason: string }[] } = { renewed: [], refused: [] };
const handlers = new Map<string, (e: { payload: unknown }) => void>();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(async (cmd: string, args: Record<string, unknown> = {}) => {
    if (cmd === "append_log_records") return void logged.push(JSON.stringify(args));
    calls.push({ cmd, args });
    switch (cmd) {
      case "list_synthesis_conflicts":
        return list;
      case "decide_synthesis_conflicts": {
        const decisions = args.decisions as ConflictDecision[];
        const stays = [...next.renewed, ...next.refused.map((r) => r.id)];
        list = {
          ...list,
          conflicts: list.conflicts.map((c) => {
            const d = decisions.find((x) => x.id === c.id);
            return d && !stays.includes(c.id) ? { ...c, decision: { use: d.use, text: d.text, at: "", value: null } } : c;
          }),
        };
        return { list, ...next };
      }
      case "undo_synthesis_conflict":
        list = { ...list, conflicts: list.conflicts.map((c) => (c.id === args.id ? { ...c, decision: undefined } : c)) };
        return { list, renewed: [], refused: [] };
      case "close_synthesis_conflicts":
        list = { ...list, conflicts: list.conflicts.filter((c) => !c.decision), notices: [] };
        return list;
      case "read_synthesis_conflict_image":
        return "data:image/png;base64,AA==";
      case "create_task":
        return { task: { id: "new" }, file: "Refunds, part 2.md" };
      case "save_task_file_contents":
        if (saveFails) throw new Error("io");
        return { checksum: "c" };
      default:
        throw new Error(`unexpected ${cmd}`);
    }
  }),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: (name: string, handler: (e: { payload: unknown }) => void) => {
    handlers.set(name, handler);
    return Promise.resolve(() => handlers.delete(name));
  },
  emit: () => Promise.resolve(),
}));

import { invoke } from "@tauri-apps/api/core";

import { flushLogs, resetLogBufferForTest } from "../../logging";
import { forgetConflicts, resetConflictsForTest } from "../../state/conflicts";
import { configureFactoryShell } from "../../state/factoryTabs";
import { readMessageSubject, setMessageSubject } from "../../state/messageSubject";
import { EACH_KIND, anna, conflictOf, listOf } from "../../test/conflicts";
import { ConflictPanel } from "./ConflictPanel";
import { ConflictsHere } from "./ConflictsHere";

beforeEach(() => {
  // The fixtures have dates of 2027, and the words leave out the year of today. Only the date is fixed.
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(2026, 5, 1));
  resetLogBufferForTest();
  resetConflictsForTest();
  setMessageSubject(null);
  calls = [];
  logged = [];
  saveFails = false;
  next = { renewed: [], refused: [] };
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

const setting = (id: string, over: Partial<Conflict> = {}) => conflictOf({ id, ...over });
const agentName = (id: string, over: Partial<Conflict> = {}): Conflict => ({ ...EACH_KIND.agent, id, ...over });

async function show(conflicts: Conflict[], props: Partial<Parameters<typeof ConflictPanel>[0]> = {}, over: Partial<ConflictList> = {}) {
  list = listOf(conflicts, over);
  render(<ConflictPanel agent="Gerald" {...props} />);
  await waitFor(() => expect(screen.queryByText("Reading…")).not.toBeInTheDocument());
}
const opened = () => screen.getByTestId("conflict-open");
const decided = () => calls.filter((c) => c.cmd === "decide_synthesis_conflicts").map((c) => c.args.decisions);

describe("ConflictPanel", () => {
  it("CFP-FR-RXVD, CFP-FR-VIUZ, CFR-FR-IERM: an answer names the value that the author saw, closes the row, and moves to the next one", async () => {
    await show([setting("a"), agentName("b")]);
    expect(within(opened()).getByRole("heading")).toHaveTextContent("Concurrent implementation runs");
    expect(screen.getAllByTestId("conflict-row")).toHaveLength(1);

    await userEvent.click(within(opened()).getByRole("button", { name: "Use 6" }));

    expect(decided()).toEqual([[{ id: "a", use: "waiting", text: undefined, seen: 2 }]]);
    expect(await screen.findByTestId("conflict-decided")).toHaveTextContent("6");
    const heading = within(opened()).getByRole("heading", { name: "Which title does Helga have?" });
    await waitFor(() => expect(heading).toHaveFocus());
    // Each act says another text, or a screen reader says the second one not at all.
    expect(screen.getByRole("status")).toHaveTextContent("Saved. 1 of 2 decided.");
    expect(screen.getByRole("contentinfo")).toHaveTextContent("1 of 2 decided");

    await userEvent.click(screen.getByRole("button", { name: /^Undo/ }));
    expect(calls[calls.length - 1]).toEqual({ cmd: "undo_synthesis_conflict", args: { id: "a" } });
    await waitFor(() => expect(within(opened()).getByRole("heading")).toHaveTextContent("Concurrent implementation runs"));
  });

  it("CFP-FR-PUSD, CFR-FR-CNKG: one button takes every answer of the agent, and Close removes what is decided", async () => {
    const onClose = vi.fn();
    const text = { ...EACH_KIND.note, id: "b", suggestion: { use: "text" as const, text: "Ask both.", reason: "Both are right." } };
    await show([setting("a", { suggestion: { use: "in_use", reason: "r" } }), text, agentName("c")], { onClose });
    await userEvent.click(screen.getByRole("button", { name: "Use the 2 answers of Gerald" }));
    expect(decided()).toEqual([
      [
        { id: "a", use: "in_use", text: undefined, seen: 2 },
        { id: "b", use: "text", text: "Ask both.", seen: "Ask Ben" },
      ],
    ]);
    expect(screen.queryByRole("button", { name: "Close" })).not.toBeInTheDocument();
    await userEvent.click(await within(opened()).findByRole("button", { name: "Use Designer" }));
    await userEvent.click(await screen.findByRole("button", { name: "Close" }));
    expect(onClose).toHaveBeenCalled();
    expect(await screen.findByText(/Nothing has two versions/)).toBeInTheDocument();
  });

  it("CFP-FR-DBKE: the record of an answer has the kinds, and no name or value", async () => {
    await show([agentName("b")]);
    await userEvent.click(screen.getByRole("button", { name: "Use Engineer" }));
    await screen.findByTestId("conflict-decided");
    flushLogs();
    const text = logged.join("");
    expect(text).toContain("agent/value");
    expect(text).not.toMatch(/Helga|Engineer|Designer/);
  });

  it("CFP-FR-USVT, CFP-FR-PUSD: the one button for all answers leaves the edits of an implemented task to their own button", async () => {
    const suggestion = { use: "waiting" as const, reason: "They are good." };
    await show([{ ...EACH_KIND.edits, id: "e", suggestion }, setting("a", { suggestion })]);
    expect(screen.getByRole("button", { name: "Make a new task" })).toHaveClass("btn--primary");
    await userEvent.click(screen.getByRole("button", { name: "Use the answer of Gerald" }));
    expect(decided()).toEqual([[{ id: "a", use: "waiting", text: undefined, seen: 2 }]]);
  });

  it("CFP-FR-UFXZ, CFP-FR-JMXC: a renewed row and a refused answer stay open and say why", async () => {
    await show([setting("a")]);
    next = { renewed: ["a"], refused: [] };
    await userEvent.click(screen.getByRole("button", { name: "Use 6" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("changed in the meantime");
    next = { renewed: [], refused: [{ id: "a", reason: "conflict_result_invalid" }] };
    await userEvent.click(screen.getByRole("button", { name: "Another number…" }));
    await userEvent.keyboard("{Escape}");
    expect(within(opened()).getByRole("heading")).toHaveFocus();
    await userEvent.click(screen.getByRole("button", { name: "Another number…" }));
    const field = screen.getByRole("spinbutton", { name: "Your number" });
    await userEvent.clear(field);
    await userEvent.type(field, "13{Enter}");
    expect(await screen.findByText(/does not fit here/)).toBeInTheDocument();
    expect(decided()[1]).toEqual([{ id: "a", use: "text", text: "13", seen: 2 }]);
    expect(screen.queryByText(/in the meantime/)).not.toBeInTheDocument();
  });

  it.each([
    ["limit", "Another time…", "90", "15", String(15 * 60_000)],
    ["date", "Another date…", "2027-02-28", "2027-04-02", "2027-04-02"],
    ["agent", "Another value…", "Engineer", "Lead", "Lead"],
    ["note", "Edit the text…", "Ask the bank", "Ask both", "Ask both"],
  ])("CFP-FR-SQJW: %s takes a value of the author, in the unit that the view shows", async (kind, button, shown, typed, text) => {
    await show([EACH_KIND[kind]]);
    await userEvent.click(screen.getByRole("button", { name: button }));
    const field = screen.getByLabelText(/^Your/);
    expect(field).toHaveValue(kind === "limit" ? Number(shown) : shown);
    fireEvent.change(field, { target: { value: typed } });
    await userEvent.click(screen.getByRole("button", { name: "Use this" }));
    expect(decided()).toMatchObject([[{ use: "text", text }]]);
  });

  it("CFP-FR-JMXC: an answer that ends later does not take away the reason of another row", async () => {
    await show([setting("a"), agentName("b")]);
    const api = vi.mocked(invoke);
    const usual = api.getMockImplementation() as NonNullable<ReturnType<typeof api.getMockImplementation>>;
    let end: (value: unknown) => void = () => undefined;
    const slow = new Promise((resolve) => (end = resolve));
    api.mockImplementationOnce(() => slow as never);
    await userEvent.click(screen.getByRole("button", { name: "Use 6" }));
    await userEvent.click(screen.getByRole("button", { name: /Which title does Helga have/ }));
    next = { renewed: [], refused: [{ id: "b", reason: "conflict_write_failed" }] };
    await userEvent.click(screen.getByRole("button", { name: "Use Engineer" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("could not be written");
    await act(async () => end({ list, renewed: [], refused: [] }));
    await userEvent.click(screen.getByRole("button", { name: /Which title does Helga have/ })).catch(() => undefined);
    expect(screen.getByRole("alert")).toHaveTextContent("could not be written");
    api.mockImplementation(usual);
  });

  it("CFP-FR-PUSD, CFP-FR-OJZC: Close in the tab closes the tab", async () => {
    list = listOf([{ ...EACH_KIND.date, decision: { use: "text", text: "2027-04-02", value: "2027-04-02", at: "" } }]);
    const close = vi.fn();
    configureFactoryShell({ close } as never);
    render(<ConflictsHere />);
    expect(await screen.findByTestId("conflict-decided")).toHaveTextContent("2 April 2027");
    await userEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(close).toHaveBeenCalledWith({ kind: "conflicts" });
    configureFactoryShell(null);
  });

  it("CFP-FR-XMAB, CFP-FR-OBDO: Decide later and Escape close the row, and nothing opens in its place", async () => {
    await show([setting("a"), agentName("b")]);
    await userEvent.click(screen.getByRole("button", { name: "Decide later" }));
    expect(screen.queryByTestId("conflict-open")).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: /Which title does Helga have/ }));
    opened().querySelector("button")?.focus();
    await userEvent.keyboard("{Escape}");
    expect(screen.getByRole("button", { name: /Which title does Helga have/ })).toHaveFocus();
    expect(screen.getAllByTestId("conflict-row")).toHaveLength(2);
    expect(decided()).toEqual([]);
  });

  it("CFP-FR-WJFO, CFP-FR-UYYQ, CFP-FR-EDFF, CFP-FR-FHKX: the agent has a reason, no reason, reads, or is not there", async () => {
    const both = [setting("a", { suggestion: { use: "in_use", reason: "It is the limit of the plan." } }), agentName("b")];
    await show(both, { isReading: true, onDiscuss: vi.fn() });
    expect(within(opened()).getByRole("button", { name: "Use 2" })).toHaveClass("btn--primary");
    expect(opened()).toHaveTextContent("It is the limit of the plan.");
    expect(screen.getByTestId("conflict-row")).toHaveTextContent("Gerald reads");
    cleanup();
    resetConflictsForTest();
    await show([setting("a", { suggestion: { reason: "I know no reason." } })]);
    expect(opened()).toHaveTextContent("I know no reason.");
    expect(within(opened()).getByRole("button", { name: "Use 2" })).not.toHaveClass("btn--primary");
    cleanup();
    resetConflictsForTest();
    await show(both, { agent: null, isReading: true, onDiscuss: vi.fn() });
    expect(screen.getByTestId("conflicts")).not.toHaveTextContent(/Gerald|limit of the plan/);
    expect(screen.queryByRole("button", { name: "Discuss" })).not.toBeInTheDocument();
    expect(within(opened()).getByRole("button", { name: "Use 2" })).toBeEnabled();
  });

  it("CFP-FR-YMCK, CFP-FR-STJB: Discuss makes the conflict the subject of the next message, and the place opens the thing", async () => {
    const onDiscuss = vi.fn();
    const open = vi.fn();
    await show([EACH_KIND.passage], { onDiscuss, openerOf: () => open });
    await userEvent.click(within(opened()).getByRole("button", { name: "Discuss" }));
    expect(onDiscuss).toHaveBeenCalled();
    expect(readMessageSubject()?.quote).toEqual({ text: "Anna Weber: The old text is there.\nYou: The old text is gone.", from: "Task Refunds, Rules" });
    await userEvent.click(within(opened()).getByRole("button", { name: "Task Refunds, Rules" }));
    expect(open).toHaveBeenCalled();
  });

  it("CFP-FR-USVT: the edits of an implemented task get a task of their own", async () => {
    await show([EACH_KIND.edits]);
    // The text is not saved, so the edits still wait. The second try makes no second task.
    saveFails = true;
    await userEvent.click(screen.getByRole("button", { name: "Make a new task" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("The edits still wait here.");
    expect(decided()).toEqual([]);
    saveFails = false;
    calls = calls.filter((c) => c.cmd !== "save_task_file_contents");
    await userEvent.click(screen.getByRole("button", { name: "Make a new task" }));
    await waitFor(() => expect(decided()).toHaveLength(1));
    expect(calls.filter((c) => /task/.test(c.cmd)).map((c) => c.args)).toEqual([
      { name: "Refunds, part 2", folder: "Pay/In", followsRunId: undefined },
      { id: "new", path: "Refunds, part 2.md", body: "A\nB\n", base: null },
    ]);
    expect(decided()[0]).toMatchObject([{ use: "in_use" }]);
  });

  it("CFP-FR-VFJH, CFP-FR-DNUX, CFP-FR-CMQD, CFP-FR-UDKF, CFP-FR-PIPB, CFP-FR-HWOK, CFP-FR-ULSH, CFP-FR-PYKA: each kind shows both versions", async () => {
    const marked = (el: HTMLElement) => [...el.querySelectorAll("ins")].map((i) => i.textContent);
    const look: Record<string, (el: HTMLElement) => void> = {
      passage: (el) => {
        expect(marked(el)).toEqual(["there", "gone"]);
        expect(el).toHaveTextContent(/Above\..*Below\./);
      },
      date: (el) => expect(within(el).getByRole("img").getAttribute("aria-label")).toContain("You 28 February 2027, Anna 15 March 2027"),
      tree: (el) => expect(within(el).getByRole("list", { name: "In Card capture" })).toHaveTextContent("BetaCard captureCard formSecure challenge"),
      links: (el) => expect(el).toHaveTextContent(/Card form.*comes before.*Secure challenge/),
      presence: (el) => expect(el).toHaveTextContent(/Anna removed it.*You wrote its text“The buyer gets a mail\.”With 2 items below it/),
      image: (el) => expect(within(el).getByRole("img", { name: "The picture of you" })).toBeInTheDocument(),
      other: (el) => expect(el).toHaveTextContent(/a = 1.*a = 2/),
      binary: (el) => expect(el).toHaveTextContent("A file of 1,200 bytes"),
    };
    for (const [kind, check] of Object.entries(look)) {
      await show([{ ...EACH_KIND[kind], ...(kind === "tree" ? { held: true } : { shared: false }) }]);
      await waitFor(() => check(opened()));
      expect(opened()).toHaveTextContent("Your answer changes only your text.");
      expect(opened()).not.toHaveTextContent("same = 1");
      cleanup();
      resetConflictsForTest();
    }
  });

  it("CFP-FR-MCEG, CFP-FR-GDMT, CFR-FR-NZAS: a notice says what a colleague decided, and an event brings the new list", async () => {
    const notice = { id: "n", unit: conflictOf().unit, piece: conflictOf().piece, was: anna(2), now: anna(8) };
    await show([], {}, { notices: [notice] });
    expect(await screen.findByTestId("conflict-notice")).toHaveTextContent("Anna decided over your versionConcurrent implementation runs: 8");
    list = listOf([setting("a")]);
    act(() => handlers.get("synthesis-conflicts-changed")?.({ payload: { open: 1 } }));
    expect(await screen.findByTestId("conflict-open")).toBeInTheDocument();
    expect(screen.queryByTestId("conflict-notice")).not.toBeInTheDocument();
    // Another project opens in the window.
    list = listOf([]);
    act(() => forgetConflicts());
    expect(await screen.findByText(/Nothing has two versions/)).toBeInTheDocument();
  });
});
