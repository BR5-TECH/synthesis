import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { makeCallRow, makeLogRow, makeOutline, makeRowPage } from "../../test/graduationFixtures";
import { draw, installLogBackend, workingRun, type LogBackend } from "../../test/graduationLogWindowHarness";
import type { GraduationCallDetail, GraduationLogRow, GraduationLogRowCall } from "../../types";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));

const AT = "2026-09-06T09:04:31Z";

let backend: LogBackend;

beforeEach(() => {
  backend = installLogBackend();
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

/** The window over these rows. It answers the rows of the log, in order. */
async function show(...rows: GraduationLogRow[]): Promise<HTMLElement[]> {
  backend.answer = () => makeRowPage({ status: "available", rows });
  draw();
  return screen.findAllByTestId("glw-row");
}

describe("the rows of the log window", () => {
  it("GLW-FR-XSRH, GLW-FR-EUHL: a message is the time and the text of the agent, with its line breaks", async () => {
    const [row] = await show(makeLogRow(1, "First.\n\nSecond.", { at: AT }));
    expect(row.querySelector(".glw-message__text")?.textContent).toBe("First.\n\nSecond.");
    // The hour is that of the local zone. Both times have the same form.
    const time = within(row).getByText(/^\d{2}:04$/);
    expect(time).toHaveAttribute("title", `${time.textContent}:31`);
    expect(row.textContent).not.toContain("2026-09-06");
  });

  it("GLW-FR-VSYG: a call is one line of its tool, its description, its command, its outcome and its duration", async () => {
    const [row] = await show(
      makeCallRow(1, { title: "Lint the workspace", target: "cargo clippy", endedAt: "2026-09-06T09:06:21Z" }),
    );
    expect(within(row).getByRole("button")).toHaveAccessibleName(
      "Bash, Lint the workspace, cargo clippy, finished, 1m 50s",
    );
    expect(within(row).getByRole("button")).toHaveAttribute("title", expect.stringMatching(/^\d{2}:04:31$/));
  });

  it("GLW-FR-VSYG: a call with no description shows its command in its place", async () => {
    const [row] = await show(makeCallRow(1, { title: null, target: "cargo fmt --check" }));
    const what = row.querySelector(".glw-call__what") as HTMLElement;
    expect(what.children).toHaveLength(1);
    expect(what.firstElementChild).toHaveTextContent("cargo fmt --check");
  });

  it.each<[Partial<GraduationLogRowCall>, string]>([
    [{ outcome: "finished" }, "finished"],
    [{ outcome: "ok" }, "ok"],
    [{ outcome: "failed", exitCode: 101 }, "exit 101"],
    [{ outcome: "failed", exitCode: 0 }, "exit 0"],
    [{ outcome: "failed" }, "failed"],
    [{ outcome: "stopped" }, "stopped"],
    [{ outcome: "no_result", endedAt: null }, "no result"],
    // The lines of an edit stand only for an edit that ended with no error.
    [{ outcome: "failed", added: 4, removed: 1 }, "failed"],
  ])("GLW-FR-TWLF: the outcome %o reads %s", async (call, words) => {
    const [row] = await show(makeCallRow(1, call));
    const outcome = row.querySelector(".glw-call__outcome") as HTMLElement;
    expect(outcome.textContent).toBe(words);
    expect(outcome).toHaveAttribute("data-outcome", call.outcome);
  });

  it("GLW-FR-TWLF: an edit shows its added and removed lines, and says them in words", async () => {
    const [row] = await show(makeCallRow(1, { tool: "Edit", outcome: "ok", added: 4, removed: 0 }));
    expect(row.querySelector(".glw-call__outcome")?.textContent).toBe("+4−0");
    expect(within(row).getByRole("button")).toHaveAccessibleName(/, 4 lines added, 0 lines removed, 3s$/);
  });

  it("GLW-FR-QUOL: the time of a running call advances without a read, and stops when the log is closed", async () => {
    vi.useFakeTimers();
    vi.setSystemTime(Date.parse(AT) + 4_000);
    backend.answer = () =>
      makeRowPage({ status: "available", rows: [makeCallRow(1, { outcome: "running", endedAt: null }, { at: AT })] });
    const view = draw();
    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });
    const took = () => document.querySelector(".glw-call__took")?.textContent;
    expect(took()).toBe("4s");
    const reads = backend.reads().length;
    await act(async () => {
      await vi.advanceTimersByTimeAsync(57_000);
    });
    expect(took()).toBe("1m 1s");
    expect(backend.reads()).toHaveLength(reads);
    view.unmount();
    // Only the flush of the log buffer can still wait.
    await vi.runOnlyPendingTimersAsync();
    expect(vi.getTimerCount()).toBe(0);
  });

  it("GLW-FR-QUOL: a call with no result shows no duration and no live mark", async () => {
    const [row] = await show(makeCallRow(1, { outcome: "no_result", endedAt: null }));
    expect(row.querySelector(".glw-call__took")?.textContent).toBe("");
    expect(row.querySelector(".dot--live")).toBeNull();
  });

  it("GLW-FR-KHGP, GLW-FR-NEBP: a record that is no message and no call is an event with its kind in words", async () => {
    const rows = await show(
      makeLogRow(1, "The service failed", { kind: "error", at: AT }),
      makeLogRow(2, "May I write?", { kind: "permission_request" }),
      makeLogRow(3, "Bash(ls)", { kind: "tool_call" }),
    );
    expect(rows.map((row) => row.querySelector(".glw-event__kind")?.textContent)).toEqual([
      "error",
      "permission asked",
      "tool call",
    ]);
    expect(rows[0]).toHaveTextContent("The service failed");
    // GLW-FR-JOIG: only a call and a step expand.
    for (const row of rows) expect(within(row).queryByRole("button")).toBeNull();
  });

  it("GLW-FR-RUNX, GLW-FR-SHAF: every text renders as escaped plain text", async () => {
    const markup = "<b>bold</b> **star** [link](https://example.test) `code`";
    const rows = await show(
      makeLogRow(1, markup),
      makeLogRow(2, markup, { kind: "error" }),
      makeCallRow(3, { tool: "<i>T</i>", title: markup, target: markup }),
    );
    expect(rows[0].querySelector(".glw-message__text")?.textContent).toBe(markup);
    expect(rows[1].querySelector(".glw-event__text")?.textContent).toBe(markup);
    expect(rows[2].querySelector(".glw-call__title")?.textContent).toBe(markup);
    for (const row of rows) expect(row.querySelector("b, i, a, code, strong, em")).toBeNull();
  });

  it("GLW-FR-XSRH: a row with no readable time shows an empty time rather than an invented one", async () => {
    const rows = await show(
      makeLogRow(1, "no clock", { at: "not a time" }),
      makeCallRow(2, {}, { at: "not a time" }),
    );
    for (const row of rows) expect(row.textContent).not.toMatch(/Invalid|NaN|undefined|null/);
  });
});

describe("the detail of a call", () => {
  const kept: GraduationCallDetail = {
    sequence: 1,
    state: "kept",
    input: { text: "timeout 60 pnpm test", cut: false },
    output: { text: "\u001b[31mFAIL\u001b[0m one.test.ts\nexit=1\n", cut: false },
    patch: null,
  };

  const expand = async (row: HTMLElement) =>
    userEvent.click(within(row).getByRole("button", { expanded: false }));

  it("GLW-FR-CVXF, GLW-FR-VIUD: it is read when the row opens, and shows the whole command and the output", async () => {
    backend.detail = () => kept;
    const [row] = await show(makeCallRow(1, { outcome: "failed", exitCode: 1 }));
    // A failed call is not opened by itself, and nothing is read for it.
    expect(backend.calls("read_graduation_call_detail")).toHaveLength(0);
    await expand(row);
    expect(await screen.findByTestId("glw-detail-input")).toHaveTextContent("timeout 60 pnpm test");
    // The sequences that only a terminal reads are left out.
    expect(screen.getByTestId("glw-detail-output").textContent).toBe("FAIL one.test.ts\nexit=1");
    expect(backend.calls("read_graduation_call_detail")).toEqual([
      { runId: "r1", phaseId: "working", pass: { kind: "pass", pass: 2 }, sequence: 1 },
    ]);
    await userEvent.click(within(row).getByRole("button", { expanded: true }));
    expect(screen.queryByTestId("glw-detail")).toBeNull();
  });

  it("GLW-FR-CVXF: an edit shows its patch in place of its output", async () => {
    backend.detail = () => ({
      ...kept,
      patch: {
        cut: false,
        lines: [
          { kind: "context", old: 9, new: 9, text: "same" },
          { kind: "del", old: 10, new: null, text: "old" },
          { kind: "add", old: null, new: 10, text: "new" },
        ],
      },
    });
    const [row] = await show(makeCallRow(1, { tool: "Edit", outcome: "ok", added: 1, removed: 1 }));
    await expand(row);
    const lines = [...(await screen.findByTestId("glw-detail-patch")).querySelectorAll(".diff-line")];
    expect(lines.map((line) => [line.getAttribute("data-kind"), line.textContent])).toEqual([
      ["context", "9same"],
      ["del", "10−old"],
      ["add", "10+new"],
    ]);
    expect(screen.queryByTestId("glw-detail-output")).toBeNull();
  });

  it("GLW-FR-CVXF, GLW-FR-RUNX: a failed edit shows why it failed and not its patch, as plain text", async () => {
    const patch = { cut: false, lines: [{ kind: "add" as const, text: "new" }] };
    backend.detail = () => ({ ...kept, output: { text: "<b>String not found</b>", cut: false }, patch });
    const [row] = await show(makeCallRow(1, { tool: "Edit", outcome: "failed" }));
    await expand(row);
    expect((await screen.findByTestId("glw-detail-output")).textContent).toBe("<b>String not found</b>");
    expect(screen.queryByTestId("glw-detail-patch")).toBeNull();
  });

  it.each<[string, Partial<GraduationCallDetail>, Partial<GraduationLogRowCall>, string]>([
    ["an empty output", { output: { text: "\n", cut: false } }, {}, "No output."],
    ["a call that runs", { output: null }, { outcome: "running", endedAt: null }, "No output yet."],
    ["a cut text", { output: { text: "a", cut: true } }, {}, "A part of this text was cut"],
    ["a detail that was not kept", { state: "not_kept" }, {}, "The detail of this call was not kept."],
    ["a call without a detail", { state: "none" }, {}, "The agent gave no detail for this call."],
  ])("GLW-FR-CVXF: %s says so in words", async (_name, over, call, words) => {
    backend.detail = () => ({ ...kept, ...over });
    const [row] = await show(makeCallRow(1, call));
    await expand(row);
    await waitFor(() => expect(row).toHaveTextContent(words));
  });

  it("GLW-FR-CVXF, GLW-FR-OJXH: a detail that cannot be read says so and can be asked for again", async () => {
    let fail = true;
    backend.detail = () => {
      if (fail) throw new Error("no_project_open");
      return kept;
    };
    const [row] = await show(makeCallRow(1));
    await expand(row);
    const failed = await within(row).findByRole("alert");
    fail = false;
    await userEvent.click(within(failed).getByRole("button", { name: "Try again" }));
    expect(await screen.findByTestId("glw-detail-output")).toBeInTheDocument();
  });

  it("GLW-FR-VIUD, GLW-FR-RQEV: a call that ends keeps its place and its open detail, which is read again", async () => {
    let ended = false;
    backend.detail = () => ({ ...kept, output: ended ? kept.output : null });
    backend.answer = (args) =>
      args.cursor
        ? makeRowPage({
            status: "available",
            rows: [makeCallRow(1, { outcome: "failed", exitCode: 2 }, { updatedSequence: 3 })],
          })
        : makeRowPage({
            status: "available",
            rows: [makeCallRow(1, { outcome: "running", endedAt: null }), makeLogRow(2, "Meanwhile.")],
          });
    draw();
    const [row] = await screen.findAllByTestId("glw-row");
    await expand(row);
    await waitFor(() => expect(row).toHaveTextContent("No output yet."));
    ended = true;
    await backend.appended({ runId: "r1", stream: "activity", latestSequence: 3 });
    expect(await screen.findByText("exit 2")).toBeInTheDocument();
    expect(await screen.findByTestId("glw-detail-output")).toHaveTextContent("FAIL");
    expect(screen.getAllByTestId("glw-row").map((r) => r.dataset.sequence)).toEqual(["1", "2"]);
  });
});

describe("the rows of a subagent", () => {
  it("GLW-FR-BZBG: they stand under their call, closed at first, and are read when it opens", async () => {
    const agent = makeCallRow(1, { tool: "Agent", title: "Read the module", childCount: 2 });
    backend.answer = (args) =>
      makeRowPage({
        status: "available",
        rows: args.parent === 1 ? [makeLogRow(2, "Inside."), makeCallRow(3)] : [agent],
      });
    draw();
    const row = await screen.findByTestId("glw-row");
    expect(row).toHaveTextContent("2 entries");
    expect(backend.calls("read_graduation_log_rows").filter((read) => read.parent)).toHaveLength(0);
    await userEvent.click(within(row).getByRole("button"));
    const children = await screen.findByRole("group", { name: "What the subagent did" });
    expect(await within(children).findByText("Inside.")).toBeInTheDocument();
    expect(within(children).getAllByTestId("glw-row")).toHaveLength(2);
  });

  it("GLW-FR-BZBG: an open subagent grows with its call, and its earlier rows can be read", async () => {
    let grown = false;
    const agent = (updatedSequence: number) =>
      makeCallRow(1, { tool: "Agent", outcome: "running", endedAt: null, childCount: 2 }, { updatedSequence });
    backend.answer = (args) => {
      if (args.parent === 1) {
        if (args.cursor) return makeRowPage({ status: "available", rows: [makeLogRow(2, "Early.")] });
        return makeRowPage({
          status: "available",
          rows: [makeLogRow(3, "Inside."), ...(grown ? [makeLogRow(4, "Later.")] : [])],
          olderCursor: { runId: "r1", stream: "activity", direction: "before", sequence: 3 },
        });
      }
      return makeRowPage({ status: "available", rows: [agent(grown ? 4 : 3)] });
    };
    draw();
    await userEvent.click(within(await screen.findByTestId("glw-row")).getByRole("button"));
    await screen.findByText("Inside.");
    await userEvent.click(screen.getByRole("button", { name: "Show the earlier entries" }));
    await screen.findByText("Early.");
    expect(screen.queryByRole("button", { name: "Show the earlier entries" })).toBeNull();
    grown = true;
    await backend.appended({ runId: "r1", stream: "activity", latestSequence: 4 });
    expect(await screen.findByText("Later.")).toBeInTheDocument();
    expect(screen.getByText("Early.")).toBeInTheDocument();
  });
});

describe("the protocol events of a narrowed log", () => {
  it("GLW-FR-UAXV: a filter hides them, the foot says so, and the control shows them in the whole log", async () => {
    backend.outline = () => makeOutline({ protocolCount: 4 });
    backend.answer = () => makeRowPage({ status: "available", rows: [makeLogRow(1, "Hello.")] });
    draw();
    await screen.findByText("Hello.");
    await userEvent.click(screen.getByRole("button", { name: "Show the protocol events" }));
    await userEvent.click(screen.getByRole("button", { name: "Calls" }));
    expect(screen.getByTestId("glw-protocol-count")).toHaveTextContent("4 protocol events hidden");
    await userEvent.click(screen.getByRole("button", { name: "Show the protocol events" }));
    expect(screen.getByRole("button", { name: "All" })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByTestId("glw-protocol-count")).toHaveTextContent("4 protocol events shown");
  });
});

describe("the protocol events", () => {
  it("GLW-FR-UAXV: they are hidden when the window opens, and one control shows them", async () => {
    backend.outline = () => makeOutline({ protocolCount: 7 });
    backend.answer = (args) =>
      makeRowPage({
        status: "available",
        rows: [
          makeLogRow(1, "Hello."),
          ...(args.protocol
            ? [makeLogRow(2, "system · task_started", { type: "protocol", kind: "diagnostic", at: AT })]
            : []),
        ],
      });
    draw();
    await screen.findByText("Hello.");
    await waitFor(() =>
      expect(screen.getByTestId("glw-protocol-count")).toHaveTextContent("7 protocol events hidden"),
    );
    expect(backend.reads()[0].protocol).toBe(false);
    await userEvent.click(screen.getByRole("button", { name: "Show the protocol events" }));
    const event = (await screen.findByText("system · task_started")).closest("[data-testid]") as HTMLElement;
    expect(event).toHaveTextContent(/^\d{2}:04:31/);
    expect(screen.getByTestId("glw-protocol-count")).toHaveTextContent("7 protocol events shown");
    await userEvent.click(screen.getByRole("button", { name: "Hide the protocol events" }));
    await waitFor(() => expect(screen.queryByText("system · task_started")).toBeNull());
  });

  it("GLW-FR-UAXV, GLW-FR-NYQF: an entry of protocol events alone does not read as an empty one", async () => {
    backend.answer = () => makeRowPage({ status: "available", rows: [] });
    draw();
    expect(await screen.findByTestId("glw-protocol-only")).toHaveTextContent("protocol events alone");
    expect(screen.queryByTestId("glw-empty")).toBeNull();
  });
});

describe("a run whose turn ends", () => {
  it("GLW-FR-DAAN: a change of the run's state reads the newest page again", async () => {
    let ended = false;
    backend.answer = () =>
      makeRowPage({
        status: "available",
        rows: [makeCallRow(1, { outcome: ended ? "no_result" : "running", endedAt: null })],
      });
    const view = draw({ run: workingRun() });
    await screen.findByText("running");
    ended = true;
    const outlines = backend.calls("read_graduation_log_outline").length;
    view.redraw({ run: workingRun({ state: "interrupted" }) });
    expect(await screen.findByText("no result")).toBeInTheDocument();
    expect(screen.getAllByTestId("glw-row")).toHaveLength(1);
    // GLW-FR-SQVR: the outline is read again too. The rows are the newest page
    // again, with no cursor.
    expect(backend.calls("read_graduation_log_outline").length).toBeGreaterThan(outlines);
    expect(backend.reads()[1].cursor ?? null).toBeNull();
  });
});
