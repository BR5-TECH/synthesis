/**
 * The milestone list of the selected run
 * (`../../../specifications/ui/GRU-graduation-runs.md` GRU-FR-WQHM, GRU-FR-NKDU,
 * GRU-FR-TBNE, GRU-FR-CYDK, GRU-FR-JHVX, GRU-FR-ZCTP, GRU-FR-ELDK, GRU-FR-LMTX,
 * GRU-FR-PCRJ, GRU-FR-VZTD, GRU-FR-FSOL, GRU-FR-PAQZ).
 *
 * The state rules are covered in `../../state/graduation/milestones.test.ts`.
 * What is asserted here is what the list reads, when it reads again, and what it
 * renders.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Profiler } from "react";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import { GRADUATION_LOG_RECORDS_APPENDED } from "../../events";
import {
  makeActivityEntry,
  makeLogPage,
  makeLogs,
  makeRun,
} from "../../test/graduationFixtures";
import type { GraduationLogPage } from "../../types";
import { GraduationRuns } from ".";
import { resetAppPreferencesCache } from "../../state/appPreferences";
import { forgetEveryDraft } from "../../state/escalationDrafts";
import { forgetEverything } from "../../state/graduationSelection";
import { makeObservability, makeQueue } from "../../test/graduationFixtures";
import { MilestoneList } from "./milestones";
import { resetLogBufferForTest } from "../../logging";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => undefined) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));

const invoked = vi.mocked(invoke);
const listened = vi.mocked(listen);

const SINCE = "2026-09-06T09:00:00Z";

/** One milestone snapshot (MLT-FR-QXAY): titles and statuses, in order. */
const snap = (items: Array<[string, string]>, now: string | null = null, since = SINCE) =>
  JSON.stringify({
    event: "milestones",
    milestones: items.map(([title, status]) => ({ title, status, since })),
    now,
  });

/** What the backend holds as `milestone` records, ascending, for the next read. */
let stored: string[];
/** Whether the next read fails. */
let failing: boolean;
/** The pages a read answers with when the test sets them, newest first. */
let pages: GraduationLogPage[] | null;

function pageOf(summaries: string[], first = 1): GraduationLogPage {
  return makeLogPage({
    status: summaries.length > 0 ? "available" : "empty",
    entries: summaries.map((summary, at) =>
      makeActivityEntry(first + at, summary, { kind: "milestone" }),
    ),
  });
}

beforeEach(() => {
  resetLogBufferForTest();
  stored = [];
  failing = false;
  pages = null;
  invoked.mockReset();
  invoked.mockImplementation(async (command: string) => {
    if (command === "append_log_records") return undefined;
    if (command !== "read_graduation_logs") throw new Error(`unexpected command ${command}`);
    if (failing) throw new Error("read failed");
    if (pages) return pages.shift();
    // GRU-FR-JHVX: the list reads the newest record alone.
    return pageOf(stored.slice(-1), stored.length);
  });
  listened.mockReset();
  listened.mockImplementation(async () => () => {});
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

function reads(): Array<Record<string, unknown>> {
  return invoked.mock.calls
    .filter(([command]) => command === "read_graduation_logs")
    .map(([, args]) => args as Record<string, unknown>);
}

/** Tell the list that the activity stream of `runId` grew, as the backend does. */
async function append(runId: string, stream = "activity") {
  const handlers = listened.mock.calls
    .filter(([name]) => name === GRADUATION_LOG_RECORDS_APPENDED)
    .map(([, handler]) => handler as (event: unknown) => void);
  await act(async () => {
    for (const handler of handlers) {
      handler({ payload: { runId, stream, latestSequence: 9 } });
    }
  });
}

function states(): string[] {
  return screen.getAllByTestId("graduation-milestone").map((row) => row.dataset.state ?? "");
}

describe("the milestone list", () => {
  it("GRU-FR-WQHM, GRU-FR-JHVX, GRU-FR-CYDK: a working run shows the milestones of its turn, read by kind", async () => {
    stored = [snap([["Read the spec", "done"], ["Write the code", "in_progress"], ["Run checks", "pending"]])];
    render(<MilestoneList run={makeRun("r1", "working", { checkpoint: { pass: 2 } as never })} />);
    const list = await screen.findByTestId("graduation-milestones");
    expect(list).toHaveAccessibleName("Milestones");
    expect(states()).toEqual(["done", "active", "pending"]);
    const rows = within(list).getAllByTestId("graduation-milestone");
    expect(rows[1]).toHaveTextContent("Active");
    expect(rows[1]).toHaveTextContent("Write the code");
    expect(reads()[0]).toMatchObject({
      runId: "r1",
      phaseId: "working",
      pass: { kind: "pass", pass: 2 },
      stream: "activity",
      kinds: ["milestone"],
    });
  });

  it("GRU-FR-NKDU: a turn with no snapshot renders no list", async () => {
    stored = ["not a snapshot"];
    render(<MilestoneList run={makeRun("r1", "working")} />);
    await waitFor(() => expect(reads()).toHaveLength(1));
    // The list is absent after a read that completed, not only after one began:
    // a snapshot that arrives next is what shows the read had been settled.
    stored = [snap([["A", "in_progress"]])];
    await append("r1");
    expect(await screen.findByTestId("graduation-milestones")).toBeInTheDocument();
    expect(states()).toEqual(["active"]);
  });

  it("GRU-FR-NKDU, GRU-FR-ELDK: a stream that answers unavailable leaves the list as it was", async () => {
    stored = [snap([["A", "pending"], ["B", "pending"]])];
    render(<MilestoneList run={makeRun("r1", "working")} />);
    await screen.findByTestId("graduation-milestones");
    pages = [makeLogPage({ status: "unavailable" })];
    await append("r1");
    await waitFor(() => expect(pages).toHaveLength(0));
    await act(async () => {});
    expect(states()).toEqual(["pending", "pending"]);
    pages = null;
    stored = [snap([["A", "pending"], ["B", "done"]])];
    await append("r1");
    await waitFor(() => expect(states()).toEqual(["pending", "done"]));
  });

  it("GRU-FR-ZCTP, GRU-FR-QKSY: an append of the activity stream of the run reads the list again", async () => {
    stored = [snap([["A", "pending"], ["B", "pending"]])];
    render(<MilestoneList run={makeRun("r1", "working")} />);
    await screen.findByTestId("graduation-milestones");
    expect(states()).toEqual(["pending", "pending"]);

    stored = [snap([["A", "in_progress"], ["B", "pending"]])];
    await append("r1");
    await waitFor(() => expect(states()).toEqual(["active", "pending"]));

    const before = reads().length;
    await append("another-run");
    await append("r1", "structured");
    expect(reads()).toHaveLength(before);
  });

  it("GRU-FR-TBNE, GRU-FR-ZCTP: a new turn starts with an empty list and reads its own phase", async () => {
    stored = [snap([["A", "pending"]])];
    const { rerender } = render(<MilestoneList run={makeRun("r1", "working")} />);
    await screen.findByTestId("graduation-milestones");

    stored = [];
    rerender(<MilestoneList run={makeRun("r1", "reviewing")} />);
    expect(screen.queryByTestId("graduation-milestones")).not.toBeInTheDocument();
    await waitFor(() => expect(reads()[reads().length - 1]).toMatchObject({ phaseId: "reviewing" }));
    expect(screen.queryByTestId("graduation-milestones")).not.toBeInTheDocument();

    stored = [snap([["Judge the change", "pending"]])];
    await append("r1");
    expect(await screen.findByText("Judge the change")).toBeInTheDocument();
    expect(screen.queryByText("A")).not.toBeInTheDocument();
  });

  it("GRU-FR-TBNE, GRU-FR-FHLE: an ended run shows its last dispatched turn, and what is not done is unknown", async () => {
    stored = [snap([["A", "done"], ["B", "in_progress"], ["C", "pending"]])];
    const run = makeRun("r1", "interrupted", {
      logs: makeLogs({
        activity: [
          { phaseId: "working", pass: 1 },
          { phaseId: "reviewing", pass: 1 },
        ],
      }),
    });
    render(<MilestoneList run={run} />);
    await screen.findByTestId("graduation-milestones");
    expect(states()).toEqual(["done", "unknown", "unknown"]);
    expect(reads()[0]).toMatchObject({ phaseId: "reviewing", pass: { kind: "pass", pass: 1 } });
  });

  it("GRU-FR-ZCTP: a terminal run is read once and listens to no append", async () => {
    stored = [snap([["A", "pending"]])];
    const run = makeRun("r1", "completed", {
      logs: makeLogs({ activity: [{ phaseId: "reviewing", pass: 1 }] }),
    });
    render(<MilestoneList run={run} />);
    await screen.findByTestId("graduation-milestones");
    expect(
      listened.mock.calls.filter(([name]) => name === GRADUATION_LOG_RECORDS_APPENDED),
    ).toHaveLength(0);
    expect(reads()).toHaveLength(1);
  });

  it("GRU-FR-JHVX, GRU-FR-PZGA: it reads the newest record alone, which is the whole list", async () => {
    stored = [
      snap([["Old plan", "in_progress"]]),
      snap([["New plan", "pending"], ["Second", "pending"]]),
    ];
    render(<MilestoneList run={makeRun("r1", "working")} />);
    await screen.findByTestId("graduation-milestones");
    expect(states()).toEqual(["pending", "pending"]);
    expect(screen.queryByText("Old plan")).toBeNull();
    expect(reads()[0]).toMatchObject({ cursor: null, limit: 1, kinds: ["milestone"] });
  });

  it("GRU-FR-ELDK, GRU-FR-VZTD: a read that fails, and a record that is no snapshot, leave the list and its time as they were", async () => {
    stored = [snap([["A", "pending"], ["B", "pending"]])];
    render(<MilestoneList run={makeRun("r1", "working")} />);
    await screen.findByTestId("graduation-milestones");
    failing = true;
    const before = reads().length;
    await append("r1");
    await waitFor(() => expect(reads().length).toBe(before + 1));
    expect(states()).toEqual(["pending", "pending"]);
    // The failed read is settled: a later read that works is applied.
    failing = false;
    stored = [...stored, "garbage"];
    const metaBefore = screen.getByTestId("graduation-milestones-meta").textContent;
    await append("r1");
    await waitFor(() => expect(reads().length).toBe(before + 2));
    await act(async () => {});
    expect(states()).toEqual(["pending", "pending"]);
    expect(screen.getByTestId("graduation-milestones-meta").textContent).toBe(metaBefore);
    stored = [...stored, snap([["A", "done"], ["B", "pending"]])];
    await append("r1");
    await waitFor(() => expect(states()).toEqual(["done", "pending"]));
  });

  it("GRU-FR-LMTX: a title is plain text, never markup", async () => {
    stored = [snap([["<b>bold</b> & <img src=x onerror=alert(1)>", "pending"]])];
    render(<MilestoneList run={makeRun("r1", "working")} />);
    const row = await screen.findByTestId("graduation-milestone");
    expect(row).toHaveTextContent("<b>bold</b> & <img src=x onerror=alert(1)>");
    expect(row.querySelector("b, img")).toBeNull();
  });
});

describe("a read that changes nothing (GRU-FR-ZCTP)", () => {
  it("GRU-FR-ZCTP: a read that returns the summaries the list holds changes nothing on screen", async () => {
    stored = [snap([["A", "in_progress"], ["B", "pending"]])];
    let commits = 0;
    render(
      <Profiler id="milestones" onRender={() => (commits += 1)}>
        <MilestoneList run={makeRun("r1", "working")} />
      </Profiler>,
    );
    const list = await screen.findByTestId("graduation-milestones");
    const settled = commits;
    for (let at = 0; at < 20; at += 1) await append("r1");
    await waitFor(() => expect(reads()).toHaveLength(21));
    await act(async () => {});
    // React can render once more before it sees that the state did not change,
    // and then bails out. A list that took each read's new array would commit
    // once for each of the twenty reads.
    expect(commits - settled).toBeLessThanOrEqual(1);
    expect(screen.getByTestId("graduation-milestones")).toBe(list);

    // A read that does change the list still shows the change.
    stored = [snap([["A", "done"], ["B", "in_progress"]])];
    await append("r1");
    await waitFor(() => expect(states()).toEqual(["done", "active"]));
    expect(commits).toBeGreaterThan(settled);
  });
});

describe("a new turn whose plan is the same (GRU-FR-TBNE, GRU-FR-ZCTP)", () => {
  it("GRU-FR-TBNE, GRU-FR-ZCTP: a new pass that reads the same summaries still shows its list", async () => {
    stored = [snap([["A", "in_progress"], ["B", "pending"]])];
    const view = render(
      <MilestoneList run={makeRun("r1", "working", { checkpoint: { pass: 1 } as never })} />,
    );
    await screen.findByTestId("graduation-milestones");
    view.rerender(
      <MilestoneList run={makeRun("r1", "working", { checkpoint: { pass: 2 } as never })} />,
    );
    await waitFor(() =>
      expect(reads().some((r) => (r.pass as { pass: number }).pass === 2)).toBe(true),
    );
    expect(await screen.findByTestId("graduation-milestones")).toBeInTheDocument();
    expect(states()).toEqual(["active", "pending"]);
  });
});

/**
 * The whole section over `runs`. A run named in `byRun` reads its own milestone
 * records; any other run reads those of `stored`.
 */
function mountSection(runs: ReturnType<typeof makeRun>[], byRun: Record<string, string[]> = {}) {
  const queue = makeQueue(runs);
  invoked.mockImplementation(async (command: string, args?: unknown) => {
    switch (command) {
      case "list_graduation_queue":
        return queue;
      case "load_app_preferences":
        return { graduationRailWidthFraction: 0.2 };
      case "list_work_streams":
        return [];
      case "read_graduation_logs": {
        const request = (args ?? {}) as { runId?: string; kinds?: string[] };
        // The progress line reads `message` records, and this file holds none.
        if (request.kinds?.[0] === "message") return pageOf([]);
        const records = byRun[String(request.runId)] ?? stored;
        return pageOf(records.slice(-1), records.length);
      }
      default:
        return undefined;
    }
  });
  resetAppPreferencesCache();
  forgetEverything();
  forgetEveryDraft();
  render(<GraduationRuns />);
}

describe("the milestone list in the run region", () => {
  it("GRU-FR-AFSW, GRU-FR-NKDU: the region shows one list at most, and none for a queued run on the same stream", async () => {
    stored = [snap([["Read instructions and specs", "in_progress"], ["Update specifications", "pending"]])];
    mountSection([
      makeRun("r1", "working", { logs: makeLogs({ activity: [{ phaseId: "working", pass: 1 }] }) }),
      makeRun("r2", "queued"),
    ]);
    const region = await screen.findByRole("region", { name: "The selected run" });
    await waitFor(() => expect(region.dataset.run).toBe("r1"));
    await screen.findByTestId("graduation-milestones");
    for (let at = 0; at < 10; at += 1) await append("r1");
    expect(screen.getAllByTestId("graduation-milestones")).toHaveLength(1);

    const row = (id: string) =>
      screen
        .getAllByTestId("graduation-row")
        .find((r) => r.getAttribute("aria-label")?.endsWith(id))!;
    for (let round = 0; round < 3; round += 1) {
      await userEvent.click(row("r2"));
      await waitFor(() => expect(region.dataset.run).toBe("r2"));
      await append("r1");
      expect(screen.queryAllByTestId("graduation-milestones")).toHaveLength(0);
      expect(screen.queryByText("Read instructions and specs")).toBeNull();

      await userEvent.click(row("r1"));
      await waitFor(() => expect(region.dataset.run).toBe("r1"));
      await screen.findByTestId("graduation-milestones");
      expect(screen.getAllByTestId("graduation-milestones")).toHaveLength(1);
    }
  });


  it("GRU-FR-WQHM: it stands under the stage row and above the change set and the pass history", async () => {
    stored = [snap([["Read the spec", "in_progress"], ["Write the code", "pending"]])];
    const queue = makeQueue([
      makeRun("r1", "working", {
        observability: makeObservability({
          stageHistory: [
            { from: "queued", to: "working", pass: 1, at: "1", reason: "work_started" },
          ],
        }),
        logs: makeLogs({ activity: [{ phaseId: "working", pass: 1 }] }),
      }),
    ]);
    invoked.mockImplementation(async (command: string, args?: unknown) => {
      switch (command) {
        case "list_graduation_queue":
          return queue;
        case "load_app_preferences":
          return { graduationRailWidthFraction: 0.2 };
        case "list_work_streams":
          return [];
        case "read_graduation_logs":
          // The progress line reads `message` records, and this file holds none.
          return (args as { kinds?: string[] } | undefined)?.kinds?.[0] === "message"
            ? pageOf([])
            : pageOf(stored.slice(-1), stored.length);
        default:
          return undefined;
      }
    });
    resetAppPreferencesCache();
    forgetEverything();
    forgetEveryDraft();
    render(<GraduationRuns />);
    const list = await screen.findByTestId("graduation-milestones");
    const stageRow = await screen.findByTestId("run-progress");
    const follows = (a: Node, b: Node) =>
      Boolean(a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING);
    expect(follows(stageRow, list)).toBe(true);
    const columns = document.querySelector(".graduation__columns");
    expect(columns).not.toBeNull();
    expect(follows(list, columns as Node)).toBe(true);
  });

  it("GRU-FR-AFSW: moving between two working runs shows only the list of the run selected", async () => {
    const turn = { logs: makeLogs({ activity: [{ phaseId: "working", pass: 1 }] }) };
    mountSection([makeRun("r1", "working", turn), makeRun("r2", "working", turn)], {
      r1: [snap([["First run step", "in_progress"]])],
      r2: [snap([["Second run step", "pending"]])],
    });
    const region = await screen.findByRole("region", { name: "The selected run" });
    const row = (id: string) =>
      screen
        .getAllByTestId("graduation-row")
        .find((r) => r.getAttribute("aria-label")?.endsWith(id))!;
    for (const [id, title, other] of [
      ["r2", "Second run step", "First run step"],
      ["r1", "First run step", "Second run step"],
      ["r2", "Second run step", "First run step"],
    ]) {
      await userEvent.click(row(id));
      await waitFor(() => expect(region.dataset.run).toBe(id));
      expect(await screen.findByText(title)).toBeInTheDocument();
      await append("r1");
      await append("r2");
      expect(screen.getAllByTestId("graduation-milestones")).toHaveLength(1);
      expect(screen.queryByText(other)).toBeNull();
    }
  });
});

describe("the times, the count, and the fold of the list", () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it("GRU-FR-VZTD, GRU-FR-PCRJ, GRU-FR-CYDK: the header counts the done milestones and says how fresh the list is, and an active milestone says how long it has been active", async () => {
    // Date and intervals are fake and move only when the test moves them, so
    // the times read the same on a slow runner.
    vi.useFakeTimers({ toFake: ["Date", "setInterval", "clearInterval"] });
    // The record of the fixture is at 09:04:31; the active milestone since 09:00.
    vi.setSystemTime(new Date("2026-09-06T09:16:40Z"));
    stored = [
      snap(
        [
          ["Map the code", "done"],
          ["Write the module", "in_progress"],
          ["Old path", "skipped"],
          ["Run the checks", "pending"],
        ],
        "Writing",
      ),
    ];
    render(<MilestoneList run={makeRun("r1", "working")} />);
    const meta = await screen.findByTestId("graduation-milestones-meta");
    expect(meta).toHaveTextContent("1 of 4 done, updated 12 min ago");
    expect(states()).toEqual(["done", "active", "skipped", "pending"]);
    const times = screen.getAllByTestId("graduation-milestone-time");
    expect(times).toHaveLength(1);
    expect(times[0]).toHaveTextContent("16 min");
    expect(screen.getAllByTestId("graduation-milestone")[2]).toHaveTextContent("Skipped");
  });

  it("GRU-FR-FSOL: the times advance once a minute without a read, and stop when the turn ends", async () => {
    vi.useFakeTimers({ toFake: ["Date", "setInterval", "clearInterval"] });
    vi.setSystemTime(new Date("2026-09-06T09:04:40Z"));
    stored = [snap([["Write the module", "in_progress"]], null, "2026-09-06T09:04:31Z")];
    const { rerender } = render(<MilestoneList run={makeRun("r1", "working")} />);
    const meta = await screen.findByTestId("graduation-milestones-meta");
    expect(meta).toHaveTextContent("0 of 1 done");
    expect(meta).toHaveTextContent("updated just now");
    expect(screen.getByTestId("graduation-milestone-time")).toHaveTextContent("under 1 min");
    const before = reads().length;
    await act(async () => {
      vi.advanceTimersByTime(3 * 60_000);
    });
    expect(meta).toHaveTextContent("updated 3 min ago");
    expect(screen.getByTestId("graduation-milestone-time")).toHaveTextContent("3 min");
    expect(reads()).toHaveLength(before);

    // GRU-FR-FHLE: once the turn ended, no time and no freshness is shown.
    rerender(
      <MilestoneList
        run={makeRun("r1", "interrupted", {
          logs: makeLogs({ activity: [{ phaseId: "working", pass: 1 }] }),
        })}
      />,
    );
    await waitFor(() => expect(states()).toEqual(["unknown"]));
    expect(screen.getByTestId("graduation-milestones-meta")).toHaveTextContent(/^0 of 1 done$/);
    expect(screen.queryByTestId("graduation-milestone-time")).toBeNull();
    // GRU-FR-FSOL: the minute timer stopped with the turn.
    expect(vi.getTimerCount()).toBe(0);
  });

  it("GRU-FR-PAQZ: a list of more than 8 folds its leading done milestones into one control", async () => {
    const items: Array<[string, string]> = [
      ["One", "done"],
      ["Two", "skipped"],
      ["Three", "done"],
      ["Four", "in_progress"],
      ["Five", "pending"],
      ["Six", "pending"],
      ["Seven", "pending"],
      ["Eight", "pending"],
      ["Nine", "pending"],
    ];
    stored = [snap(items)];
    render(<MilestoneList run={makeRun("r1", "working")} />);
    const fold = await screen.findByTestId("graduation-milestones-fold");
    expect(fold).toHaveTextContent("3 done or skipped");
    expect(fold).toHaveAttribute("aria-expanded", "false");
    expect(screen.getAllByTestId("graduation-milestone")).toHaveLength(6);
    expect(screen.queryByText("One")).toBeNull();
    expect(screen.getByTestId("graduation-milestones-meta")).toHaveTextContent("2 of 9 done");

    await userEvent.click(fold);
    expect(fold).toHaveAttribute("aria-expanded", "true");
    expect(screen.getAllByTestId("graduation-milestone")).toHaveLength(9);
    expect(screen.getByText("One")).toBeInTheDocument();
    // The fold stays as set when the list reads again.
    stored = [...stored, snap(items, "Still writing")];
    await append("r1");
    await waitFor(() => expect(reads().length).toBeGreaterThan(1));
    expect(screen.getAllByTestId("graduation-milestone")).toHaveLength(9);
    await userEvent.click(fold);
    expect(screen.getAllByTestId("graduation-milestone")).toHaveLength(6);
  });

  it("GRU-FR-PAQZ: a fold of done milestones alone says done", async () => {
    stored = [
      snap([
        ...Array.from({ length: 4 }, (_, at) => [`D${at}`, "done"] as [string, string]),
        ...Array.from({ length: 5 }, (_, at) => [`P${at}`, "pending"] as [string, string]),
      ]),
    ];
    render(<MilestoneList run={makeRun("r1", "working")} />);
    const fold = await screen.findByTestId("graduation-milestones-fold");
    expect(fold.textContent).toBe("4 done");
    await userEvent.click(fold);
    expect(fold.textContent).toBe("Hide 4 done");
  });

  it("GRU-FR-PAQZ: a list of 8 shows every milestone and no fold", async () => {
    stored = [snap(Array.from({ length: 8 }, (_, at) => [`M${at}`, "done"] as [string, string]))];
    render(<MilestoneList run={makeRun("r1", "working")} />);
    await screen.findByTestId("graduation-milestones");
    expect(screen.getAllByTestId("graduation-milestone")).toHaveLength(8);
    expect(screen.queryByTestId("graduation-milestones-fold")).toBeNull();
  });
});
