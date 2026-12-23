/**
 * The Graduation runs section: the run region
 * (`../../../specifications/ui/GRU-graduation-runs.md`). The reads, the rail
 * together with the region, and the boundary are in `index.sections.test.tsx`.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { forgetEverything } from "../../state/graduationSelection";
import { summary } from "../../test/streamFixtures";
import {
  makeEscalation,
  makeMergeRun,
  makeObservability,
  makePass,
  makeQueue,
  makeRun,
} from "../../test/graduationFixtures";
import {
  backend,
  commands,
  fire,
  invoked,
  isListing,
  leafPaths,
  open,
  openAll,
  resetRunsBackend,
} from "../../test/graduationRunsHarness";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => undefined) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));

beforeEach(resetRunsBackend);
afterEach(() => {
  cleanup();
  // The drag test stubs a method on HTMLElement.prototype, which every later
  // test in this file would otherwise inherit.
  vi.restoreAllMocks();
});

describe("the run region", () => {
  it("GRU-FR-MYFA: it renders the project's runs in the project's own run order", async () => {
    // The project's order, the alphabetical order and the timestamp order all
    // disagree, so a sort of any kind is visible.
    const named = (id: string, name: string, at: string) =>
      makeRun(id, "queued", {
        createdAt: at,
        input: { ...makeRun(id).input, draftName: name },
      });
    backend.queue = makeQueue([
      named("r3", "Zulu", "2026-09-06T11:00:00Z"),
      named("r1", "Alpha", "2026-09-06T09:00:00Z"),
      named("r2", "Mike", "2026-09-06T10:00:00Z"),
    ]);
    await open();
    await waitFor(() =>
      expect(screen.getAllByTestId("graduation-row")).toHaveLength(3),
    );
    expect(
      screen
        .getAllByTestId("graduation-row")
        .map((row) => row.getAttribute("aria-label")),
    ).toEqual(["Zulu", "Alpha", "Mike"]);
  });

  it("GRU-FR-FITU: a run at rest in the section offers the routes the shell gave", async () => {
    backend.queue = makeQueue([makeRun("r1", "blocked")]);
    const base = invoked.getMockImplementation()!;
    invoked.mockImplementation(async (command, args) =>
      command === "list_work_streams" ? [summary({ id: "s-1" })] : base(command, args),
    );
    const onFollowUp = vi.fn();
    await open({ places: { onFollowUp, onOpenTerminal: vi.fn() } });

    const button = await screen.findByRole("button", { name: "Follow-up task" });
    await waitFor(() => expect(button).not.toHaveAttribute("aria-disabled"));
    await userEvent.click(button);

    expect(onFollowUp).toHaveBeenCalledWith("r1");
  });

  it("GRU-FR-UKNC: the selected run names the stream it runs in", async () => {
    await open();
    expect(await screen.findByTestId("graduation-provenance")).toHaveTextContent(
      "editor-work",
    );
  });

  it("GRU-FR-IZKI, GRU-FR-BRJS: the condition line and the timeline render what the persisted record holds", async () => {
    backend.queue = makeQueue([
      makeRun("r1", "reviewing", {
        checkpoint: { pass: 2 },
        observability: makeObservability({
          currentStage: "review",
          stageCondition: "active",
          passes: [makePass({ pass: 1 }), makePass({ pass: 2 })],
        }),
      }),
    ]);
    await open();
    // GRU-FR-LBPR: the stage the record stands at, and the pass it is on.
    expect(await screen.findByTestId("graduation-condition")).toHaveTextContent(
      "Review · pass 2 of 2",
    );
    expect(screen.getByTestId("run-timeline-review")).toHaveTextContent("Pass 2 · review");
    expect(screen.queryByTestId("run-progress")).toBeNull();
  });

  it("GRU-FR-HKBD: a queued run renders its place in its own stream's queue", async () => {
    backend.queue = makeQueue([
      makeRun("r1", "queued"),
      makeRun("r2", "queued", { autoStart: false }),
    ]);
    await open();
    await userEvent.click(await screen.findByRole("button", { name: "Run r2" }));
    const row = await screen.findByTestId("graduation-condition");
    // One run stands ahead of it in that stream's queue, and it says so as
    // well as saying that it will not start on its own.
    expect(row).toHaveTextContent("1 ahead of it in the stream");
    expect(row).toHaveTextContent("auto-start off");
  });

  it("GRU-FR-UKNC: a run whose stream is gone names it and says it is gone", async () => {
    backend.queue = makeQueue([makeRun("r1", "completed", { streamId: "" })]);
    await openAll();
    expect(await screen.findByTestId("graduation-provenance")).toHaveTextContent(
      /no longer exists/,
    );
  });

  it.each([
    ["blocked", { blocker: { code: "docker_unavailable", message: "m" } }, "graduation-blocker"],
    [
      "interrupted",
      { interruption: { reason: "author_pause", at: "2026-09-06T09:08:00Z", detail: "" } },
      "graduation-interruption",
    ],
    ["failed", { failure: { code: "container_unavailable" } }, "graduation-failure"],
  ] as const)(
    "GRU-FR-BRJS: a %s run has a paragraph of its own, so the condition line says nothing",
    async (state, over, paragraph) => {
      backend.queue = makeQueue([makeRun("r1", state, over as never)]);
      await openAll();
      expect(await screen.findByTestId(paragraph)).toBeInTheDocument();
      expect(screen.queryByTestId("graduation-condition")).toBeNull();
    },
  );

  it("RTL-FR-JGVW, RTL-FR-BOGV: a merge run at a version this build does not recognise keeps its conflicts, with no state", async () => {
    backend.queue = makeQueue([
      makeMergeRun("m1", "working", {
        observability: makeObservability({ observabilityVersion: 2 as 1 }),
      }),
    ]);
    await open();
    expect(await screen.findByTestId("run-conflict-C1")).toHaveTextContent("GRD-graduation.md");
    expect(screen.getByTestId("run-conflict-C1")).not.toHaveTextContent("unresolved");
    expect(screen.queryByTestId("run-timeline")).toBeNull();
  });

  it("GRU-FR-CKOB: a record this build does not recognise loses the timeline and nothing else", async () => {
    backend.queue = makeQueue([
      makeRun("r1", "queued", {
        autoStart: false,
        observability: makeObservability({ observabilityVersion: 2 }),
        checkpoint: { changedPaths: ["src/a.ts"] },
      }),
    ]);
    await open();
    // Everything else about the run still renders.
    expect(await screen.findByTestId("graduation-provenance")).toBeInTheDocument();
    expect(screen.queryByTestId("run-pass-strip")).toBeNull();
    expect(screen.queryByTestId("run-timeline")).toBeNull();
    expect(screen.queryByTestId("run-progress")).toBeNull();
    expect(screen.queryByTestId("run-findings-ledger")).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Changed · 1 path" }));
    expect(leafPaths(screen.getByTestId("graduation-changes"))).toEqual(["src/a.ts"]);
    expect(screen.getByTestId("graduation-condition")).toHaveTextContent(
      /auto-start off/,
    );
  });

  it("GRU-FR-LBPR: a blocked run states what blocks it and the act that clears it", async () => {
    backend.queue = makeQueue([
      makeRun("r1", "blocked", {
        blocker: {
          code: "review_checkout_failed",
          message: "The review checkout could not be created.",
          clearsBy: "Continue the run.",
          attempt: 1,
        },
      }),
    ]);
    await open();
    const blocker = await screen.findByTestId("graduation-blocker");
    expect(blocker).toHaveTextContent("The review checkout could not be created.");
    expect(blocker).toHaveTextContent("Continue the run.");
  });

  it("GRU-FR-FZCN: a run resting for the author on a repeated blocker states it and offers Continue", async () => {
    backend.queue = makeQueue([
      makeRun("r1", "awaiting_author", {
        blocker: {
          code: "review_checkout_failed",
          message:
            "symlink refused: /Users/someone/.synthesis/g/g1/rv/node_modules/.pnpm/mdn-data",
          clearsBy: "Continue the run to try the review again.",
          attempt: 2,
        },
      }),
    ]);
    await open();

    // GRU-FR-LBPR: the account of what stopped it renders in this state too.
    const blocker = await screen.findByTestId("graduation-blocker");
    expect(blocker).toHaveTextContent("The review could not be given a checkout to stand in.");
    expect(blocker).toHaveTextContent("It stopped here 2 times in a row.");

    // The backend's own string is detail beneath, never the sentence itself.
    const detail = await screen.findByTestId("graduation-blocker-detail");
    expect(detail).toHaveTextContent("symlink refused");
    expect(
      blocker.firstChild?.textContent ?? "",
      "the headline carries the internal path",
    ).not.toContain("/Users/");

    // GRU-FR-FZCN: Continue is still offered — the rail's and the region's.
    expect(screen.getAllByRole("button", { name: /continue/i }).length).toBeGreaterThan(0);
  });

  it("GRU-FR-BHJO: an interrupted run states why it stopped and offers Continue", async () => {
    backend.queue = makeQueue([
      makeRun("r1", "interrupted", {
        interruption: {
          reason: "application_shutdown",
          detail: "The application closed while it was working.",
          at: "2026-09-06T09:20:00Z",
        },
      }),
    ]);
    await open();
    expect(await screen.findByTestId("graduation-interruption")).toHaveTextContent(
      "Stopped when the application closed",
    );
    const region = screen.getByRole("region", { name: "The selected run" });
    expect(within(region).getByRole("button", { name: "Continue" })).toBeInTheDocument();
  });

  it("GRU-FR-BHJO, GRU-FR-QLRQ, RTL-FR-YXWK: a run stopped at its time limit names it and routes to the setting", async () => {
    backend.queue = makeQueue([
      makeRun("r1", "interrupted", {
        observability: makeObservability({ stageCondition: "stopped", passes: [makePass()] }),
        interruption: {
          reason: "execution_timeout",
          detail: "The agent turn ran for 2 h and reached the execution time limit of 2 h.",
          at: "2026-10-03T22:02:36Z",
        },
      }),
    ]);
    const onOpenSettings = vi.fn();
    await open({ onOpenSettings });
    const notice = await screen.findByTestId("graduation-interruption");
    expect(notice).toHaveTextContent("Stopped — the turn reached its time limit");
    expect(notice).toHaveTextContent("reached the execution time limit of 2 h");
    // RTL-FR-YXWK: the phase the turn stopped in reads as stopped, not working.
    const work = screen.getByTestId("run-timeline-work");
    expect(work).toHaveTextContent("stopped");
    expect(work).toHaveTextContent("the turn reached its time limit");
    expect(work).not.toHaveTextContent("working");
    await userEvent.click(within(notice).getByRole("button", { name: "Change the time limit" }));
    // GRU-FR-QLRQ: the route names the Time per turn slider.
    expect(onOpenSettings).toHaveBeenCalledWith("project/graduation:stage-time-limit");
    // GRU-FR-QLRQ: the route opens settings and does not continue the run.
    expect(commands()).not.toContain("continue_graduation_run");
  });

  it("GRU-FR-XHDI, GXD-FR-QUCP: a run whose Microsandbox VM could not start renders the whole detail with the runtime message and offers Continue", async () => {
    const detail =
      "The Microsandbox VM could not start: the sandbox runtime could not read its own catalog. Correct the cause, or choose None in Global settings, in the Isolation section. Then use Continue. The sandbox runtime reported: image error: database error: (code: 26) file is not a database";
    backend.queue = makeQueue([
      makeRun("r1", "interrupted", {
        interruption: { reason: "launch_failed", detail, at: "2026-10-03T22:02:36Z" },
      }),
    ]);
    await open();
    const notice = await screen.findByTestId("graduation-interruption");
    expect(notice).toHaveTextContent("Stopped — the agent turn could not start");
    expect(notice).toHaveTextContent(detail);
    const region = screen.getByRole("region", { name: "The selected run" });
    expect(within(region).getByRole("button", { name: "Continue" })).toBeInTheDocument();
  });

  it("GRU-FR-XHDI: a run whose Docker daemon in the VM is not available renders the detail and offers Continue, with no control for the choice", async () => {
    const detail =
      "The Microsandbox VM could not start: the Docker daemon in the VM is not available. Add dockerd to the project's image, or select No isolation for Docker-in-Docker in Project settings, in the Docker section. Then use Continue.";
    backend.queue = makeQueue([
      makeRun("r1", "interrupted", {
        interruption: { reason: "launch_failed", detail, at: "2026-11-02T14:02:36Z" },
      }),
    ]);
    await open({ onOpenSettings: vi.fn() });
    expect(await screen.findByTestId("graduation-interruption")).toHaveTextContent(detail);
    const region = screen.getByRole("region", { name: "The selected run" });
    expect(within(region).getByRole("button", { name: "Continue" })).toBeInTheDocument();
    for (const control of [...within(region).queryAllByRole("button"), ...within(region).queryAllByRole("radio")]) {
      expect(control).not.toHaveAccessibleName(/isolation|socket|settings|docker/i);
    }
  });

  it("GRU-FR-QLRQ, GRU-FR-BHJO: a run stopped on any other cause offers no route to the time limit", async () => {
    backend.queue = makeQueue([
      makeRun("r1", "interrupted", {
        interruption: {
          reason: "agent_exited",
          detail: "The agent process stopped with exit code 137 before it gave an answer.",
          at: "2026-10-03T22:02:36Z",
        },
      }),
    ]);
    await open({ onOpenSettings: vi.fn() });
    const notice = await screen.findByTestId("graduation-interruption");
    expect(notice).toHaveTextContent("Stopped — the agent process exited");
    expect(within(notice).queryByRole("button", { name: "Change the time limit" })).toBeNull();
  });

  it("GRU-FR-TFEZ: a run whose stream branch the remote did not take says so, once, and is not blocked by it", async () => {
    backend.queue = makeQueue([
      makeRun("r1", "completed", {
        standingWorkOutcome: {
          commit: "a91bc04",
          pushed: false,
          pushFailure: { code: "github_unreachable" },
        },
      }),
    ]);
    await openAll();
    const said = await screen.findAllByTestId("graduation-push-refused");
    expect(said).toHaveLength(1);
    expect(said[0]).toHaveTextContent(/was not pushed: the remote could not be reached/);
    expect(said[0]).toHaveTextContent(/not stopped by it/);
    // It is a report and not a condition: the run is where its own state puts
    // it, and no blocker stands beside it.
    expect(screen.queryByTestId("graduation-blocker")).toBeNull();
    expect(
      within(screen.getByRole("region", { name: "The selected run" })).queryByRole(
        "button",
        { name: /Push/ },
      ),
    ).toBeNull();
  });

  it("GRU-FR-TFEZ: a run whose push landed, and one that asked for none, say nothing about it", async () => {
    backend.queue = makeQueue([
      makeRun("r1", "completed", {
        standingWorkOutcome: { commit: "a91bc04", pushed: true },
      }),
      makeRun("r2", "completed", { standingWorkOutcome: { commit: "a91bc04" } }),
    ]);
    await openAll();
    await screen.findByRole("region", { name: "The selected run" });
    expect(screen.queryByTestId("graduation-push-refused")).toBeNull();
  });

  it("GRU-FR-QYEE: a failed run states the typed failure and offers Discard run alone", async () => {
    backend.queue = makeQueue([
      makeRun("r1", "failed", {
        observability: makeObservability({ observabilityVersion: 2 }),
        failure: {
          code: "container_unavailable",
          message: "No container was available.",
          retryable: false,
        },
      }),
    ]);
    await openAll();
    // Read from the run rather than from its progress record, so a record this build
    // cannot render never takes it away.
    expect(await screen.findByTestId("graduation-failure")).toHaveTextContent(
      "No container was available.",
    );
    const region = screen.getByRole("region", { name: "The selected run" });
    expect(
      within(region).getByRole("button", { name: "Discard run" }),
    ).toBeInTheDocument();
    expect(within(region).queryByRole("button", { name: "Revert" })).toBeNull();
    expect(within(region).queryByRole("button", { name: "Pause" })).toBeNull();
  });

  it("GRU-FR-RRNN, GRU-FR-TXLW: the change set is the paths and no judgement of them", async () => {
    const paths = ["src/a.ts", "src/a.test.ts", "specifications/ui/EDT-editor.md"];
    backend.queue = makeQueue([makeRun("r1", "working", { checkpoint: { changedPaths: paths } })]);
    await open();
    const changes = await screen.findByTestId("graduation-changes");
    await userEvent.click(within(changes).getByRole("button", { name: "Changed · 3 paths" }));
    // A list this short opens every folder (GRU-FR-HEQB), so every path is a
    // row, in tree order: folders first, then names.
    expect(leafPaths(changes)).toEqual([
      "specifications/ui/EDT-editor.md",
      "src/a.test.ts",
      "src/a.ts",
    ]);
    // Each row states its name and nothing else: no verdict on a path.
    expect(
      Array.from(changes.querySelectorAll<HTMLElement>("[data-path]")).map(
        (row) => row.textContent,
      ),
    ).toEqual(["EDT-editor.md", "a.test.ts", "a.ts"]);
    // And each folder states its name and its count and nothing else.
    expect(
      Array.from(changes.querySelectorAll<HTMLElement>("[data-folder]")).map(
        (row) => row.textContent,
      ),
    ).toEqual(["specifications/ui1, 1 path", "src2, 2 paths"]);
    expect(
      within(changes).getByRole("button", { name: "specifications/ui, 1 path" }),
    ).toHaveAttribute("aria-expanded", "true");
    expect(
      within(changes).getByRole("button", { name: "src, 2 paths" }),
    ).toHaveAttribute("aria-expanded", "true");
  });

  it("GRU-FR-WJHV: work an ignore rule hides is counted and named", async () => {
    backend.queue = makeQueue([
      makeRun("r1", "working", {
        checkpoint: { hiddenPaths: [".synthesis/drafts/a.md"], hiddenPathsOmitted: 5 },
      }),
    ]);
    await open();
    const hidden = await screen.findByTestId("graduation-hidden");
    await userEvent.click(
      within(hidden).getByRole("button", { name: "Hidden by ignore rules · 1 path" }),
    );
    expect(leafPaths(hidden)).toEqual([".synthesis/drafts/a.md"]);
    expect(hidden).toHaveTextContent("5 more are not listed.");
  });

  it("GRU-FR-NUCJ, GRU-FR-HEQB: a reload of the same run keeps what the author closed", async () => {
    const run = (paths: string[]) =>
      makeRun("r1", "working", { checkpoint: { changedPaths: paths } });
    backend.queue = makeQueue([run(["src/a/x.ts", "src/b/y.ts"])]);
    await open();
    const list = await screen.findByRole("button", { name: "Changed · 2 paths" });
    await userEvent.click(list);
    await userEvent.click(screen.getByRole("button", { name: "a, 1 path" }));
    await userEvent.click(list);

    backend.queue = makeQueue([run(["src/a/x.ts", "src/b/y.ts", "src/c/z.ts"])]);
    await fire("graduation-run-changed");
    const head = await screen.findByRole("button", { name: "Changed · 3 paths" });
    expect(head).toHaveAttribute("aria-expanded", "false");
    await userEvent.click(head);
    expect(screen.getByRole("button", { name: "a, 1 path" })).toHaveAttribute(
      "aria-expanded",
      "false",
    );
    expect(screen.getByRole("button", { name: "c, 1 path" })).toHaveAttribute(
      "aria-expanded",
      "true",
    );
  });

  it("GRU-FR-NUCJ: another run's list is closed, whatever the author opened before", async () => {
    backend.queue = makeQueue([
      makeRun("r1", "working", { checkpoint: { changedPaths: ["src/a.ts"] } }),
      makeRun("r2", "working", { checkpoint: { changedPaths: ["src/b.ts"] } }),
    ]);
    await open();
    const region = await screen.findByRole("region", { name: "The selected run" });
    const selectedRun = region.dataset.run;
    await userEvent.click(
      await within(region).findByRole("button", { name: "Changed · 1 path" }),
    );
    expect(
      within(region).getByRole("button", { name: "Changed · 1 path" }),
    ).toHaveAttribute("aria-expanded", "true");

    const other = screen
      .getAllByTestId("graduation-row")
      .find((row) => !row.getAttribute("aria-label")?.endsWith(selectedRun ?? ""));
    expect(other).toBeDefined();
    await userEvent.click(other!);
    await waitFor(() => expect(region.dataset.run).not.toBe(selectedRun));
    expect(
      within(region).getByRole("button", { name: "Changed · 1 path" }),
    ).toHaveAttribute("aria-expanded", "false");
  });

  it("GRU-FR-OZAR: the action row stands in the foot bar, the last thing in the region", async () => {
    backend.queue = makeQueue([makeRun("r1", "working", { checkpoint: { changedPaths: ["src/a.ts"] } })]);
    await open();
    const region = await screen.findByRole("region", { name: "The selected run" });
    await screen.findByTestId("graduation-provenance");
    const foot = region.querySelector<HTMLElement>(".graduation__foot");
    expect(foot).not.toBeNull();
    expect(region.lastElementChild).toBe(foot);
    expect(foot!.querySelector(".graduation__actions")).not.toBeNull();
    expect(
      within(foot!).getByRole("button", { name: "Open change" }),
    ).toBeInTheDocument();
  });

  it("GRU-FR-QYEE / GRU-FR-DVWY: a completed run names its commits and offers Revert", async () => {
    backend.queue = makeQueue([
      makeRun("r1", "completed", { commits: ["c0ffee1", "beefcaf"] }),
    ]);
    await openAll();
    expect(await screen.findByTestId("graduation-commits")).toHaveTextContent(
      /2 commits/,
    );
    const region = screen.getByRole("region", { name: "The selected run" });
    await userEvent.click(within(region).getByRole("button", { name: "Revert" }));
    await waitFor(() => expect(commands()).toContain("revert_graduation_run"));
    expect(screen.getByTestId("graduation-row-announcement")).toHaveTextContent(
      "Reverted the run's commits.",
    );
  });

  it("GRU-FR-RZDI: every run routes to its source draft, by id", async () => {
    const onOpenDraft = vi.fn();
    await open({ onOpenDraft });
    await userEvent.click(await screen.findByRole("button", { name: "Open change" }));
    expect(onOpenDraft).toHaveBeenCalledWith("draft-r1");
  });

  it("GRU-FR-GLSO: the section offers no way to graduate a draft", async () => {
    await open();
    const region = await screen.findByRole("region", { name: "The selected run" });
    // The region is rendering a run, and what it offers on it is what the run's
    // state affords and nothing that would start one.
    expect(within(region).getByTestId("graduation-state")).toBeInTheDocument();
    // What it offers on the run is what that run's state affords, and nothing
    // that would start a graduation.
    expect(
      [...region.querySelectorAll(".graduation__actions button")].map(
        (button) => button.textContent,
      ),
    ).toEqual(["Open change", "Pause", "Discard run"]);
    expect(screen.queryByRole("button", { name: /graduate|implement/i })).toBeNull();
  });

  it("GRU-FR-MRPE: agent text renders as escaped plain text", async () => {
    backend.queue = makeQueue([
      makeRun("r1", "blocked", {
        blocker: {
          code: "x",
          message: "# Head <b>bold</b>",
          clearsBy: "Continue it.",
          attempt: 1,
        },
      }),
    ]);
    await open();
    const blocker = await screen.findByTestId("graduation-blocker");
    expect(blocker.querySelector("b")).toBeNull();
    expect(blocker.textContent).toContain("<b>bold</b>");
  });

  it("GRU-FR-FZCN: an escalation renders once, and the action row carries no second route to it", async () => {
    backend.queue = makeQueue([
      makeRun("r1", "awaiting_author", { escalation: makeEscalation() }),
    ]);
    await open();
    expect(await screen.findByTestId("graduation-escalation")).toBeInTheDocument();
    expect(screen.getAllByTestId("discussion-questions-submit")).toHaveLength(1);
    expect(screen.queryByRole("button", { name: /^Answer/ })).toBeNull();
  });

  it("GRU-FR-XKCB: a run that waits on its questions offers the answers and Discard run, and no Continue", async () => {
    backend.queue = makeQueue([
      makeRun("r1", "awaiting_author", { escalation: makeEscalation(), commits: ["c0ffee1"] }),
    ]);
    await open();
    const region = await screen.findByRole("region", { name: "The selected run" });
    expect(within(region).getByTestId("graduation-escalation")).toBeInTheDocument();
    expect(within(region).getByRole("button", { name: "Discard run" })).toBeInTheDocument();
    expect(within(region).getByRole("button", { name: "Revert" })).toBeInTheDocument();
    expect(within(region).queryByRole("button", { name: /^(Continue|Resume)\b/ })).toBeNull();
    cleanup();

    // A run that rests for the author without questions still offers Continue.
    backend.queue = makeQueue([makeRun("r2", "awaiting_author")]);
    await open();
    const rested = await screen.findByRole("region", { name: "The selected run" });
    expect(within(rested).getByRole("button", { name: "Continue" })).toBeInTheDocument();
  });

  it("GRU-FR-XKCB: questions a record still names while a turn runs are not offered for an answer", async () => {
    // Each state with the control that proves its region rendered.
    const anchors = [
      ["queued", "Discard run"],
      ["working", "Pause"],
      ["reviewing", "Pause"],
      ["interrupted", "Continue"],
      ["blocked", "Continue"],
    ] as const;
    for (const [state, anchor] of anchors) {
      invoked.mockClear();
      forgetEverything();
      backend.queue = makeQueue([makeRun(`r-${state}`, state, { escalation: makeEscalation() })]);
      await open();
      const region = await screen.findByRole("region", { name: "The selected run" });
      expect(region.getAttribute("data-run")).toBe(`r-${state}`);
      expect(within(region).getByRole("button", { name: anchor })).toBeInTheDocument();
      expect(region.getAttribute("data-awaiting")).toBeNull();
      expect(within(region).queryByTestId("graduation-escalation")).toBeNull();
      expect(screen.queryByTestId("discussion-questions-submit")).toBeNull();
      cleanup();
    }
  });

  it("GRU-FR-XKCB: the region gives the room to the questions only while the run waits on the author", async () => {
    backend.queue = makeQueue([makeRun("r1", "awaiting_author", { escalation: makeEscalation() })]);
    await open();
    const region = await screen.findByRole("region", { name: "The selected run" });
    expect(region.getAttribute("data-awaiting")).toBe("true");
  });

  it("RTL-FR-DMRK: the timeline follows the run the author selects", async () => {
    backend.queue = makeQueue([
      makeRun("r1", "working"),
      makeRun("r2", "completed", {
        checkpoint: { pass: 2 },
        observability: makeObservability({
          passes: [
            makePass({ pass: 1, status: "failed", verdict: "revise" }),
            makePass({ pass: 2, status: "passed", verdict: "ready" }),
          ],
        }),
      }),
    ]);
    await openAll();
    await userEvent.click(await screen.findByRole("button", { name: "Run r2" }));
    // The timeline is the one of the run now selected: its two passes, and
    // nothing of the run before it.
    expect(await screen.findByTestId("run-timeline-pass-1")).toBeInTheDocument();
    expect(screen.getByTestId("run-timeline-review")).toHaveTextContent("Pass 2 · review");
    expect(screen.getAllByTestId("run-timeline-end")).toHaveLength(1);
  });
});
