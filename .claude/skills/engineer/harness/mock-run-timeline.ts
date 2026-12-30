/*
 * Runs for the run timeline (RTL-run-timeline.md), for UI auditing only. Each
 * one stands in one state that the timeline must show:
 *
 * - `rt-work`    pass 3 works: items, addresses, a revised plan, open findings.
 * - `rt-review`  pass 3 is in review: the live re-check of the open findings.
 * - `rt-ask`     pass 2 asks a question while an item is in progress.
 * - `rt-spent`   the last pass asked for a revision, so the budget is spent.
 * - `rt-done`    completed after two passes, with advisory findings.
 * - `rt-merge`   a merge run on its second pass, with conflicts.
 * - `rt-merged`  a completed pull run.
 *
 * Append a snapshot while the window is open with
 * `window.__appendGraduationActivity(runId, "working" | "review", pass, "milestone", json)`.
 */

type Fields = Record<string, any>;

export interface ActivitySeed {
  sequence: number;
  at: string;
  phaseId: string;
  pass: number | null;
  kind: string;
  summary: string;
}

const at = (minutesAgo: number) =>
  new Date(Date.now() - minutesAgo * 60_000).toISOString().slice(0, 19) + "Z";

const item = (title: string, status: string, since: number, addresses: string[] = []) => ({
  title,
  status,
  since: at(since),
  ...(addresses.length > 0 ? { addresses } : {}),
});

const milestone = (title: string, status: string, since: number, items: Fields[] = []) => ({
  title,
  status,
  since: at(since),
  ...(items.length > 0 ? { items } : {}),
});

const snapshot = (
  revision: number,
  milestones: Fields[],
  now: string | null = null,
  planChange?: string,
) =>
  JSON.stringify({
    event: "milestones",
    schema: 2,
    revision,
    ...(planChange ? { plan_change: planChange } : {}),
    milestones,
    now,
  });

type Entry = [phaseId: string, pass: number | null, minutesAgo: number, kind: string, summary: string];

const records = (entries: Entry[]): ActivitySeed[] =>
  entries.map(([phaseId, pass, ago, kind, summary], index) => ({
    sequence: index + 1,
    at: at(ago),
    phaseId,
    pass,
    kind,
    summary,
  }));

const finding = (id: string, severity: string, description: string, file: string, correction: string) => ({
  id,
  severity,
  description,
  affectedFiles: [file],
  correction,
});

const F = {
  r11: finding("R1.1", "critical", "An expired token still opens a session when the clock of the server is behind.", "src/session/validate.rs", "Compare against the issue time, not the local clock."),
  r12: finding("R1.2", "major", "The refresh path drops the scope of the first token.", "src/session/refresh.rs", "Carry the scope into the new token."),
  r13: finding("R1.3", "minor", "The error text names the wrong header.", "src/http/errors.rs", "Name `Authorization`."),
  r21: finding("R2.1", "major", "Two refreshes at the same time give two valid tokens.", "src/session/refresh.rs", "Take the session lock before the exchange."),
  r22: finding("R2.2", "minor", "A test sleeps for one second.", "tests/session_refresh.rs", "Wait for the state instead."),
};

const entry = (pass: number, held: Fields, status: string, unresolvedCount = 0, note: string | null = null) => ({
  pass,
  finding: held,
  status,
  unresolvedCount,
  note,
});

const passRecord = (pass: number, started: number, ended: number | null, over: Fields = {}) => ({
  pass,
  status: ended === null ? "working" : "failed",
  task: "Refresh a session without a new sign-in, and keep its scope.",
  verdict: null,
  rationale: null,
  findings: [],
  startedAt: at(started),
  endedAt: ended === null ? null : at(ended),
  ...over,
});

const input = (id: string, name: string) => ({
  draftId: `d-${id}`,
  draftName: name,
  prompt: `${name}.`,
  promptChecksum: `sha-${id}`,
  capturedAt: at(120),
});

const checkpoint = (pass: number, over: Fields = {}) => ({
  pass,
  passLimit: 4,
  passFloor: 1,
  changedPaths: ["src/session/refresh.rs", "src/session/validate.rs", "tests/session_refresh.rs"],
  hiddenPaths: [],
  hiddenPathsOmitted: 0,
  pendingEscalationAnswers: [],
  verdictRefusals: 0,
  findings: [],
  ...over,
});

const observability = (stage: string, condition: string, passes: Fields[], stageHistory: Fields[] = []) => ({
  observabilityVersion: 1,
  currentStage: stage,
  stageCondition: condition,
  queue: { waitReason: null, leftQueuedAt: at(100) },
  stageHistory,
  revisionHistory: [],
  passes,
});

const firstPass = passRecord(1, 100, 80, {
  verdict: "revise",
  rationale: "The refresh works, but an expired token can still open a session.",
  findings: [F.r11, F.r12, F.r13],
  nextInstruction: "Settle the three findings. Start with R1.1, because it is a security defect.",
});

const secondPass = passRecord(2, 80, 40, {
  verdict: "revise",
  rationale: "The scope and the text are right now. The clock check is still wrong for a token with no issue time.",
  findings: [F.r21, F.r22],
  priorFindings: [
    { id: "R1.1", status: "unresolved", note: "A token without an issue time still passes." },
    { id: "R1.2", status: "resolved" },
    { id: "R1.3", status: "resolved" },
  ],
  nextInstruction: "Settle R1.1, R2.1 and R2.2.",
});

const ledger = [
  entry(1, F.r11, "open", 1, "A token without an issue time still passes."),
  entry(1, F.r12, "resolved"),
  entry(1, F.r13, "resolved"),
  entry(2, F.r21, "open"),
  entry(2, F.r22, "open"),
];

const firstTurn: Entry[] = [
  ["queued", null, 100, "started", "The run was queued"],
  ["working", 1, 82, "milestone", snapshot(1, [
    milestone("Read the session code", "done", 95),
    milestone("Add the refresh exchange", "done", 88),
    milestone("Test the exchange", "done", 82),
  ])],
  ["review", 1, 81, "message", "Reading the change"],
];

const secondTurn: Entry[] = [
  ["working", 2, 45, "milestone", snapshot(1, [
    milestone("Settle the findings", "done", 50, [
      item("Compare against the issue time", "done", 60, ["R1.1"]),
      item("Carry the scope into the new token", "done", 55, ["R1.2"]),
      item("Name the right header", "done", 50, ["R1.3"]),
    ]),
    milestone("Run the checks", "done", 45),
  ])],
  ["review", 2, 44, "message", "Reading the change"],
];

const planBefore = [
  milestone("Settle the open findings", "in_progress", 38, [
    item("Refuse a token with no issue time", "done", 30, ["R1.1"]),
    item("Take the lock before the exchange", "in_progress", 28, ["R2.1"]),
    item("Drop the sleep from the test", "pending", 38, ["R2.2"]),
  ]),
  milestone("Document the lock", "pending", 38),
  milestone("Run the checks", "pending", 38),
];

const planNow = [
  milestone("Settle the open findings", "in_progress", 38, [
    item("Refuse a token with no issue time", "done", 30, ["R1.1"]),
    item("Give each session one refresh queue, because the lock is held across a network call", "in_progress", 12, ["R2.1"]),
    item("Drop the sleep from the test", "pending", 38, ["R2.2"]),
    item("Move the lock to the store", "skipped", 14),
  ]),
  milestone("Prove two refreshes at the same time", "pending", 14),
  milestone("Run the checks", "pending", 38),
];

const mergePaths = ["src/session/refresh.rs", "src/session/store.rs", "specifications/core/SES-sessions.md"];

const mergeData = (over: Fields = {}) => ({
  name: "Merge session-refresh",
  streamBranch: "synthesis/stream/session-refresh",
  baseBranch: "main",
  publication: { kind: "commit", message: "Merge session-refresh into main" },
  changedPaths: [...mergePaths, "src/http/errors.rs"],
  unresolvedPaths: mergePaths,
  conflicts: [
    { path: mergePaths[0], baseChange: "updated", streamChange: "updated" },
    { path: mergePaths[1], baseChange: "deleted", streamChange: "updated" },
    { path: mergePaths[2], baseChange: "updated", streamChange: "updated" },
  ],
  ...over,
});

// RTL-FR-BUPD: the branch updates of `rt-work`, in an earlier and the current pass.
const update = (pass: number, ago: number, result: string, over: Fields = {}) => ({
  pass, requestedAt: at(ago), completedAt: at(ago), sourceBranch: "origin/main", result,
  conflictingPaths: [], updatedPaths: 0, ...over,
});

const branchUpdates = [
  update(2, 70, "updated", { updatedPaths: 6 }),
  update(3, 36, "updated", {
    updatedPaths: 14,
    conflictingPaths: [
      "src/session/refresh.rs",
      "src/components/SessionSettings/RefreshPolicyEditor/useRefreshPolicyValidationStateWithServerClockSkewCorrection.test.tsx",
    ],
  }),
  update(3, 20, "up_to_date"),
  update(3, 9, "failed", { failure: "github_token_selection_required" }),
];

const M = finding("R1.1", "major", "The merged queue drops the timeout that main added.", mergePaths[0], "Keep the timeout of main in the queue of the stream.");

/** The seeded runs. `make` is the stream-run maker of `mock-core.ts`. */
export function timelineRunSeeds(makeRun: (over: Fields) => Fields): Fields[] {
  const make = (over: Fields) => makeRun({ enqueuedAt: at(100), createdAt: at(100), updatedAt: at(5), ...over });
  return [
    make({
      id: "rt-work", taskId: "d-rt-work", state: "working", workTurns: 3, reviewTurns: 2,
      streamId: "s-rt", streamName: "session-refresh",
      input: input("rt-work", "Refresh a session"),
      branchUpdates,
      checkpoint: checkpoint(3, { findings: ledger }),
      observability: observability("working", "active", [firstPass, secondPass, passRecord(3, 40, null)]),
    }),
    make({
      id: "rt-review", taskId: "d-rt-review", state: "reviewing", workTurns: 3, reviewTurns: 2,
      streamId: "s-rt", streamName: "session-refresh",
      input: input("rt-review", "Refresh a session in review"),
      checkpoint: checkpoint(3, { findings: ledger }),
      observability: observability("review", "active", [firstPass, secondPass, passRecord(3, 40, null)], [
        { from: "working", to: "review", pass: 3, at: at(6), reason: "review_started" },
      ]),
    }),
    make({
      id: "rt-ask", taskId: "d-rt-ask", state: "awaiting_author", workTurns: 2, reviewTurns: 1,
      streamId: "s-rt", streamName: "session-refresh",
      input: input("rt-ask", "Refresh a session with a question"),
      checkpoint: checkpoint(2, { findings: [entry(1, F.r11, "open"), entry(1, F.r12, "open"), entry(1, F.r13, "open")] }),
      escalation: {
        origin: "work",
        raisedAt: at(5),
        reason: "The specification does not say what happens to a token that was issued before the upgrade.",
        questions: [{
          position: 1,
          question: "What must a session with an old token do?",
          options: [
            { answer: "sign in", summary: "Ask for a new sign-in", description: "Each old session ends at the upgrade." },
            { answer: "keep", summary: "Keep it until it expires", description: "Old sessions run out in 24 hours." },
          ],
        }],
      },
      observability: observability("working", "waiting", [firstPass, passRecord(2, 80, null)]),
    }),
    make({
      id: "rt-spent", taskId: "d-rt-spent", state: "awaiting_author", workTurns: 2, reviewTurns: 2,
      streamId: "s-rt", streamName: "session-refresh",
      input: input("rt-spent", "Refresh a session with a spent budget"),
      checkpoint: checkpoint(2, { passLimit: 2, findings: ledger }),
      observability: observability("review", "waiting", [firstPass, secondPass]),
    }),
    make({
      id: "rt-done", taskId: "d-rt-done", state: "completed", workTurns: 2, reviewTurns: 2,
      streamId: "s-rt", streamName: "session-refresh",
      input: input("rt-done", "Refresh a session, completed"),
      checkpoint: checkpoint(2, {
        passLimit: 2,
        findings: [entry(1, F.r11, "resolved"), entry(1, F.r12, "resolved"), entry(1, F.r13, "resolved"), entry(2, F.r22, "advisory")],
      }),
      observability: observability("done", "complete", [
        firstPass,
        passRecord(2, 80, 40, {
          status: "passed", verdict: "revise", advisory: true,
          rationale: "The behavior is right. One test can be better.",
          findings: [F.r22],
          priorFindings: ["R1.1", "R1.2", "R1.3"].map((id) => ({ id, status: "resolved" })),
        }),
      ]),
    }),
    make({
      id: "rt-merge", taskId: null, state: "working", workTurns: 2, reviewTurns: 1,
      streamId: "s-rt", streamName: "session-refresh",
      input: input("rt-merge", "Merge session-refresh"),
      merge: mergeData(),
      checkpoint: checkpoint(2, { passLimit: 2, changedPaths: mergePaths, findings: [entry(1, M, "open")] }),
      observability: observability("working", "active", [
        passRecord(1, 60, 30, {
          task: "Resolve the three paths that Git could not merge.",
          verdict: "revise", rationale: "One side lost its timeout.", findings: [M],
          nextInstruction: "Settle R1.1.",
        }),
        passRecord(2, 30, null, { task: "Resolve the three paths that Git could not merge." }),
      ]),
    }),
    make({
      id: "rt-merged", taskId: null, state: "completed", workTurns: 1, reviewTurns: 1,
      streamId: "s-rt", streamName: "session-refresh",
      input: input("rt-merged", "Pull origin/main into main"),
      merge: mergeData({
        name: "Pull origin/main into main",
        streamBranch: "origin/main",
        pull: { branch: "main", upstream: "origin/main", source: "upstream", worktreePath: "/Users/demo/dev/acme", strategy: "merge" },
        result: { published: "commit", commit: "9f2c1ab4d5e6f708192a3b4c5d6e7f8091a2b3c4", mergedPaths: mergePaths },
      }),
      checkpoint: checkpoint(1, { passLimit: 2, changedPaths: mergePaths }),
      observability: observability("done", "complete", [
        passRecord(1, 60, 30, { status: "passed", verdict: "ready", rationale: "Both sides are kept." }),
      ]),
    }),
  ];
}

/** The activity records of the seeded runs, by run ID. */
export function timelineActivitySeeds(): Record<string, ActivitySeed[]> {
  return {
    "rt-work": records([
      ...firstTurn,
      ...secondTurn,
      ["working", 3, 28, "milestone", snapshot(1, planBefore, "Reading the refresh path")],
      ["working", 3, 12, "milestone", snapshot(2, planNow, "Writing the refresh queue", "The lock is held across a network call, so one queue for each session replaces it.")],
      ["working", 3, 1, "message", "The queue drains in order. Next is the timeout of a waiting refresh."],
    ]),
    "rt-review": records([
      ...firstTurn,
      ...secondTurn,
      ["working", 3, 7, "milestone", snapshot(2, planNow.map((held) => ({
        ...held,
        status: "done",
        ...(held.items ? { items: held.items.map((step: Fields) => ({ ...step, status: step.status === "skipped" ? "skipped" : "done" })) } : {}),
      })))],
      ["review", 3, 2, "milestone", snapshot(1, [
        milestone("Re-check the open findings", "in_progress", 5, [
          item("R1.1 Token with no issue time", "done", 3, ["R1.1"]),
          item("R2.1 Two refreshes at the same time", "in_progress", 2, ["R2.1"]),
          item("R2.2 Test that sleeps", "pending", 5, ["R2.2"]),
        ]),
        milestone("Read the rest of the work", "pending", 5),
      ], "Reading the refresh queue")],
    ]),
    "rt-ask": records([
      ...firstTurn,
      ["working", 2, 6, "milestone", snapshot(1, [
        milestone("Settle the findings", "in_progress", 60, [
          item("Compare against the issue time", "in_progress", 20, ["R1.1"]),
          item("Carry the scope into the new token", "pending", 60, ["R1.2"]),
          item("Name the right header", "pending", 60, ["R1.3"]),
        ]),
        milestone("Run the checks", "pending", 60),
      ])],
    ]),
    "rt-spent": records([...firstTurn, ...secondTurn]),
    "rt-done": records([...firstTurn, ...secondTurn]),
    "rt-merge": records([
      ["working", 1, 32, "milestone", snapshot(1, [
        milestone("Resolve the conflicts", "done", 32, [
          item("Join the queue and the timeout", "done", 40, ["C1"]),
          item("Move the store change to its new file", "done", 36, ["C2"]),
          item("Join the two requirement lists", "done", 32, ["C3"]),
        ]),
      ])],
      ["review", 1, 31, "message", "Reading the merge"],
      ["working", 2, 4, "milestone", snapshot(1, [
        milestone("Settle the finding", "in_progress", 20, [
          item("Put the timeout back in the queue", "in_progress", 8, ["C1", "R1.1"]),
          item("Check that the store builds", "pending", 20, ["C2"]),
          item("Read the requirement list again", "done", 10, ["C3"]),
        ]),
      ], "Editing the queue")],
    ]),
    "rt-merged": records([
      ["working", 1, 32, "milestone", snapshot(1, [milestone("Resolve the conflicts", "done", 32)])],
      ["review", 1, 31, "message", "Reading the merge"],
    ]),
  };
}
