/*
 * The runs of the Factory stand-in (`mock-factory.ts`), for UI auditing only:
 * the run tab (FRT), the proof line of the run region (GRU-FR-DRXO through
 * GRU-FR-IHCV), and the proof commands of POD.
 *
 * - `run-t7` asks a question while its work turn still runs: it is `working`
 *   with a live tool-form escalation that waits about 25 min from page load
 *   (GRU-FR-TWVA, GRU-FR-APOD, GEA-FR-EZLF, FRT-FR-LNLO; the answering surface,
 *   Ask @agent). With `?factoryRestingQuestion` it rests in `awaiting_author`
 *   on an envelope escalation instead (the rail badge `asks you`).
 * - `run-x1` failed after three passes that each said `revise` (the failure view).
 * - `run-t1` completed with a saved proof (Proof of delivery, Open proof). With
 *   `?factoryProofMissing` its proof is missing, so Make proof again shows.
 * - `g-proof` is a draft run in `proving` (Making the proof of delivery).
 */

import { NOT_HANDLED } from "./mock-github-polling";

const flag = (name: string) => new URLSearchParams(location.search).has(name);

const minutesAgo = (n: number) => new Date(Date.now() - n * 60_000).toISOString();

/**
 * GXD-FR-QPXW: `run-t7` holds a live tool-form escalation, unless
 * `?factoryRestingQuestion` asks for the rest in `awaiting_author`. The inbox
 * row of the question reads the same instant (DIB-FR-VRDP).
 */
export const T7_RESTS = flag("factoryRestingQuestion");
export const T7_LIVE_UNTIL = T7_RESTS ? null : new Date(Date.now() + 25 * 60_000).toISOString();

type Run = Record<string, any>;

const input = (draftId: string, draftName: string) => ({
  draftId,
  draftName,
  prompt: `${draftName}.`,
  promptChecksum: `sha-${draftId}`,
  capturedAt: minutesAgo(90),
});

const finding = (description: string) => ({
  severity: "major",
  description,
  affectedFiles: ["src/inbox/order.ts"],
  correction: "Sort by kind first, then by age.",
});

const pass = (n: number, status: string, verdict: string | null, findings: Run[] = []) => ({
  pass: n,
  status,
  task: "Group the inbox by what blocks work.",
  verdict,
  rationale: verdict ? "The order of equal-priority items is not stable." : null,
  findings,
  startedAt: minutesAgo(80 - n * 10),
  endedAt: status === "working" ? null : minutesAgo(75 - n * 10),
});

let proofMissing = flag("factoryProofMissing");

/** The seeded runs. `make` is the stream-run maker of `mock-core.ts`. */
export function factoryRunSeeds(make: (over: Run) => Run): Run[] {
  return [
    make({
      id: "run-t7",
      draftId: "d-velocity",
      state: T7_RESTS ? "awaiting_author" : "working",
      streamId: "s-t7",
      streamName: "factory/t7",
      input: input("d-velocity", "Velocity check"),
      checkpoint: { pass: 2, passLimit: 3, passFloor: 1, changedPaths: ["src/risk/velocity.ts"], hiddenPaths: [], hiddenPathsOmitted: 0, pendingEscalationAnswers: [], verdictRefusals: 0 },
      escalation: {
        origin: "work",
        raisedAt: minutesAgo(4),
        ...(T7_LIVE_UNTIL ? { route: "tool", liveUntil: T7_LIVE_UNTIL } : {}),
        reason: "The review asked for atomic writes of the velocity window. The change request says durable, but not where.",
        questions: [
          {
            position: 1,
            question: "Where does the velocity window live?",
            options: [
              { answer: "file", summary: "One JSON file for each project", description: "Replaced atomically through FsAccess." },
              { answer: "store", summary: "The SQLite store next to the run queue", description: "One transaction keeps both in step." },
            ],
          },
        ],
      },
      observability: {
        observabilityVersion: 1,
        currentStage: "working",
        stageCondition: "waiting",
        stageHistory: [{ from: "queued", to: "working", pass: 2, at: minutesAgo(12), reason: "review_revision" }],
        passes: [pass(1, "failed", "revise", [finding("The window is not durable.")]), pass(2, "working", null)],
      },
      proof: { state: "pending" },
      createdAt: minutesAgo(90),
      updatedAt: minutesAgo(4),
    }),
    make({
      id: "run-x1",
      draftId: "d-decline",
      state: "failed",
      streamId: "s-x1",
      streamName: "factory/x1",
      input: input("d-decline", "Decline message"),
      failure: { code: "review_did_not_settle", message: "The review did not end inside the pass budget." },
      checkpoint: { pass: 3, passLimit: 3, passFloor: 1, changedPaths: ["src/inbox/order.ts"], hiddenPaths: [], hiddenPathsOmitted: 0, pendingEscalationAnswers: [], verdictRefusals: 0 },
      observability: {
        observabilityVersion: 1,
        currentStage: "review",
        stageCondition: "stopped",
        stageHistory: [],
        passes: [
          pass(1, "failed", "revise", [finding("Order of equal-priority items is not stable."), finding("No test for ties."), finding("Log names a title.")]),
          pass(2, "failed", "revise", [finding("Order of equal-priority items is not stable.")]),
          pass(3, "failed", "revise", [finding("Same. The implementer sorts by age, the reviewer expects kind first.")]),
        ],
      },
      proof: { state: "off" },
      createdAt: minutesAgo(120),
      updatedAt: minutesAgo(18),
    }),
    make({
      id: "run-t1",
      draftId: "d-tok",
      state: "completed",
      streamId: "s-t1",
      streamName: "factory/t1",
      input: input("d-tok", "Tokenize card numbers"),
      commits: ["c0ffee1"],
      observability: {
        observabilityVersion: 1,
        currentStage: "done",
        stageCondition: "complete",
        stageHistory: [],
        passes: [pass(1, "passed", "ready")],
      },
      proof: proofMissing
        ? { state: "missing", error: "timed_out" }
        : { state: "saved", path: ".synthesis/proofs/run-t1.html", commit: "c0ffee2", size: 18_432 },
      createdAt: minutesAgo(200),
      updatedAt: minutesAgo(30),
    }),
    make({
      id: "g-proof",
      draftId: "d-proof",
      state: "proving",
      input: input("d-proof", "Proof step demo"),
      commits: ["c0ffee3"],
      observability: {
        observabilityVersion: 1,
        currentStage: "review",
        stageCondition: "active",
        stageHistory: [],
        passes: [pass(1, "passed", "ready")],
      },
      proof: { state: "running" },
      createdAt: minutesAgo(20),
      updatedAt: minutesAgo(1),
    }),
  ];
}

const PROOF_PAGE = [
  "<!doctype html><html><head><title>Proof of delivery</title>",
  "<style>body{font:14px system-ui;margin:24px;max-width:720px} del{background:#fde2e2} ins{background:#dff3ea}</style>",
  "</head><body>",
  "<h1>Tokenize card numbers</h1>",
  "<p>The hosted checkout tokenizes the card number before any server sees it.</p>",
  "<h2>Before</h2><pre><del>POST /pay { number: \"4242…\" }</del></pre>",
  "<h2>After</h2><pre><ins>POST /pay { token: \"tok_…\" }</ins></pre>",
  "<p><a href=\"https://example.com\">A link that does not navigate</a></p>",
  "<script>document.body.append('a script ran')</script>",
  "</body></html>",
].join("");

/** POD: `restart_proof_step` and `read_proof`; NOT_HANDLED for every other command. */
export function factoryRunInvoke(cmd: string, a: Record<string, any>, runs: Run[]): unknown {
  switch (cmd) {
    case "read_proof": {
      const run = runs.find((r) => r.id === a.runId);
      if (!run) return Promise.reject("run_not_found");
      if (run.proof?.state !== "saved") return Promise.reject("proof_not_saved");
      return { path: run.proof.path, html: PROOF_PAGE, size: PROOF_PAGE.length };
    }
    case "restart_proof_step": {
      const run = runs.find((r) => r.id === a.runId);
      if (!run) return Promise.reject("run_not_found");
      if (run.proof?.state !== "missing") return Promise.reject("proof_not_missing");
      proofMissing = false;
      run.proof = { state: "running" };
      return { ...run };
    }
    default:
      return NOT_HANDLED;
  }
}
