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
 * - `run-t7` also holds two agent notes and two follow-ups (GRU-FR-LKDU through
 *   GRU-FR-VNOS), and the inbox lists its warning and its proposed follow-up.
 *   With `?runNotesLong` the warning and the proposed follow-up carry a long
 *   text, a long title, and one long word, so the overflow of a row shows.
 * - With `?steerCli=on_read` the work turn of `run-t7` is a live, steerable
 *   CLI turn (one Send button, RSG-FR-MOJT); with `?steerCli=off` it is a live
 *   CLI turn that takes no steering (RSG-FR-XAEI).
 *
 * The proof button of the draft tab and of the OpenSpec change tab (GRU-FR-RVPW):
 * `?proof=<state>` sets the state of every draft and change (`saved`, `making`,
 * `missing`, `not_here`, `none`), and `window.__setProof(state)` changes it
 * while the page runs. With no flag, `d-1`, `d-tok`, and each change hold a
 * saved proof, `d-proof` is making one, and each other draft has none.
 * `?proofRefuse=<code>` refuses `read_draft_proof` with that code (for example
 * `proof_replaced`), so the refusal beside the button shows (GRU-FR-PVLA).
 */

import { NOT_HANDLED } from "./mock-github-polling";

const flag = (name: string) => new URLSearchParams(location.search).has(name);

function fireFactory(name: string) {
  queueMicrotask(() => {
    const emit = (globalThis as Record<string, unknown>).__fireBusEvent as
      | ((n: string, p?: unknown) => void)
      | undefined;
    emit?.(name, {});
  });
}

let proofState = new URLSearchParams(location.search).get("proof");
(window as unknown as Record<string, unknown>).__setProof = (state: string) => {
  proofState = state;
  const emit = (globalThis as Record<string, unknown>).__fireBusEvent as
    | ((n: string, p?: unknown) => void)
    | undefined;
  emit?.("graduation-run-changed", { runId: "run-t1", state: "completed" });
};

/** POD-FR-COMT: the status of a proof, with `fallback` where no flag sets one. */
function proofStatus(draftId: string, runId: string, fallback: string) {
  const state = proofState ?? fallback;
  if (state === "none") return { state };
  return {
    state,
    draftId,
    ...(state === "saved" ? { runId } : {}),
    ...(state === "missing" ? { error: "timed_out" } : {}),
  };
}

const minutesAgo = (n: number) => new Date(Date.now() - n * 60_000).toISOString();

/**
 * GXD-FR-QPXW: `run-t7` holds a live tool-form escalation, unless
 * `?factoryRestingQuestion` asks for the rest in `awaiting_author`. The inbox
 * row of the question reads the same instant (DIB-FR-VRDP).
 */
export const T7_RESTS = flag("factoryRestingQuestion");
export const T7_LIVE_UNTIL = T7_RESTS ? null : new Date(Date.now() + 25 * 60_000).toISOString();

type Run = Record<string, any>;

/** RSG-FR-MOJT / RSG-FR-XAEI: the live CLI turn of `?steerCli=on_read|off`. */
const steerCli = new URLSearchParams(location.search).get("steerCli");
const cliTurn =
  steerCli === "on_read" || steerCli === "off"
    ? {
        turnKind: "work",
        backend: { kind: "cli", vendor: "claude_code" },
        steerable: steerCli === "on_read",
        delivery: steerCli === "on_read" ? "on_read" : "prompt",
      }
    : null;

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

/**
 * RNF-FR-HEJN / GRU-FR-LKDU..VNOS: the agent notes and the follow-ups of
 * `run-t7`. One warning that waits (an inbox `agent_note` row), one info
 * note that is acknowledged, one proposed task (an inbox `follow_up` row),
 * and one accepted defect with its draft.
 */
const LONG = flag("runNotesLong");
const LONG_WORD = "src/risk/velocity/window/storage/atomicReplaceThroughFsAccessWithoutTemporaryFiles.ts";
const LONG_NOTE =
  "The velocity tests skip the leap-second case, and the window code below the change has the same gap. " +
  `The file ${LONG_WORD} also writes the window without a sync. `.repeat(3) +
  "I did not change it, because the change request names only the check.";
const LONG_TITLE =
  "Move the velocity window and its history to the shared SQLite store next to the run queue, so one transaction keeps both in step, " +
  `and remove ${LONG_WORD}`;

const T7_NOTES = (): Run[] => [
  {
    id: "n1",
    level: "warning",
    text: LONG
      ? LONG_NOTE
      : "The velocity tests skip the leap-second case. <b>Not markup</b>: the window code below the change has the same gap.",
    turnKind: "work",
    pass: 2,
    at: minutesAgo(9),
    state: "new",
  },
  {
    id: "n2",
    level: "info",
    text: "I used the existing clock helper instead of adding a new one.",
    turnKind: "work",
    pass: 1,
    at: minutesAgo(40),
    state: "acknowledged",
    acknowledgedAt: minutesAgo(30),
  },
];

const T7_FOLLOW_UPS = (): Run[] => [
  {
    id: "f1",
    kind: "task",
    title: LONG ? LONG_TITLE : "Move the velocity window to the shared store",
    description: "The window lives in a file of its own.\nMove it to the SQLite store next to the run queue, so one transaction keeps both in step.",
    reason: LONG
      ? `Out of the scope of this task: the change request names only the check. ${LONG_WORD}`
      : "Out of the scope of this task: the change request names only the check.",
    turnKind: "review",
    pass: 1,
    at: minutesAgo(35),
    state: "proposed",
  },
  {
    id: "f2",
    kind: "defect",
    title: "Decline message drops the currency",
    description: "The decline message prints the amount without its currency code.",
    reason: "Found while reading the decline path. It is not part of the velocity check.",
    turnKind: "work",
    pass: 1,
    at: minutesAgo(50),
    state: "accepted",
    decidedAt: minutesAgo(20),
    draftId: "d-2",
    changeRequestFeatureId: "f3",
  },
];

/** The seeded `run-t7`, so the inbox rows read its notes and follow-ups. */
let t7: Run | null = null;

/**
 * DIB-FR-PGHP / DIB-FR-OTGI: the inbox rows of the proposed follow-ups and of
 * the warning notes in the state `new` of `run-t7`.
 */
export function runNoteInboxRows(kind: "follow_up" | "agent_note"): Run[] {
  if (!t7) return [];
  if (kind === "follow_up") {
    return (t7.followUps as Run[])
      .filter((f) => f.state === "proposed")
      .map((f) => ({
        id: `fu:run-t7:${f.id}`,
        kind: "follow_up",
        group: "approvals",
        title: f.title,
        itemId: "t7",
        itemIds: ["t7"],
        featureIds: ["PAY-3"],
        runId: "run-t7",
        proposalRef: { kind: "follow_up", id: f.id },
        askedBy: "implementation agent",
        waitingCount: 0,
        since: f.at,
      }));
  }
  return (t7.agentNotes as Run[])
    .filter((n) => n.level === "warning" && n.state === "new")
    .map((n) => ({
      id: `n:run-t7:${n.id}`,
      kind: "agent_note",
      group: "reminders",
      title: String(n.text).slice(0, 120),
      itemId: "t7",
      itemIds: ["t7"],
      featureIds: ["PAY-3"],
      runId: "run-t7",
      proposalRef: { kind: "note", id: n.id },
      askedBy: "implementation agent",
      waitingCount: 0,
      since: n.at,
    }));
}

/** What the run-note commands need of `mock-core.ts`. */
export interface RunNoteHooks {
  /** RNF-FR-OBWT: one draft in the root of the drafts folder. */
  createDraft: (name: string, prompt: string) => { id: string };
  /** RNF-FR-OEPU: the run changed, so the surfaces read it again. */
  changed: (run: Run) => void;
}

/** The seeded runs. `make` is the stream-run maker of `mock-core.ts`. */
export function factoryRunSeeds(make: (over: Run) => Run): Run[] {
  t7 = make({
    id: "run-t7",
    draftId: "d-velocity",
    state: T7_RESTS ? "awaiting_author" : "working",
    streamId: "s-t7",
    streamName: "factory/t7",
    input: input("d-velocity", "Velocity check"),
    checkpoint: {
      pass: 2, passLimit: 3, passFloor: 1, changedPaths: ["src/risk/velocity.ts"], hiddenPaths: [], hiddenPathsOmitted: 0, pendingEscalationAnswers: [], verdictRefusals: 0,
      // GRU-FR-LKDU: one decision, so the Escalations log stands below the notes.
      decisions: [{ question: "Which clock does the window read?", answer: "monotonic", summary: "The monotonic clock of the process", turn: "work", pass: 1 }],
    },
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
    proof: { state: "pending", draftId: "d-tok" },
    // RSG-FR-MOJT / RSG-FR-XAEI: `?steerCli=on_read` or `?steerCli=off` gives
    // the work turn a live CLI turn (the same one as `g-21` in `mock-core.ts`).
    ...(cliTurn ? { liveTurn: cliTurn } : {}),
    agentNotes: T7_NOTES(),
    followUps: T7_FOLLOW_UPS(),
    createdAt: minutesAgo(90),
    updatedAt: minutesAgo(4),
  });
  return [
    t7,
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
      // MGD-FR-LZFV: what the review found for each behavior.
      behaviors: [
        { behavior: "A card number becomes a token before it is stored", state: "confirmed", note: "tokens.test.ts covers the store." },
        { behavior: "A card that is not valid shows its reason", state: "confirmed" },
        { behavior: "The same card gives the same token for one merchant", state: "confirmed", note: "tokens.test.ts covers two calls." },
        { behavior: "The form keeps its text after a refused card", state: "not_clear", note: "No test shows it. Enter a card that is not valid and look at the form." },
      ],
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
        ? { state: "missing", draftId: "d-tok", error: "timed_out" }
        : { state: "saved", draftId: "d-tok", size: 18_432 },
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
      proof: { state: "running", draftId: "d-proof" },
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

/**
 * POD: `restart_proof_step`, the reads of a proof, and its status. RNF: `acknowledge_agent_note`,
 * `create_note_draft` and `decide_follow_up` for every seeded run. NOT_HANDLED for every other
 * command. `?runNotesRefuse=<code>` refuses each run-note command with that
 * code (for example `follow_up_decided`), so the inline refusal shows.
 */
export function factoryRunInvoke(
  cmd: string,
  a: Record<string, any>,
  runs: Run[],
  hooks: RunNoteHooks,
): unknown {
  switch (cmd) {
    case "acknowledge_agent_note": {
      const refuse = new URLSearchParams(location.search).get("runNotesRefuse");
      if (refuse) return Promise.reject(refuse);
      const run = runs.find((r) => r.id === a.runId);
      if (!run) return Promise.reject("run_not_found");
      const note = (run.agentNotes ?? []).find((n: Run) => n.id === a.noteId);
      if (!note) return Promise.reject("unknown_note");
      if (note.state === "new") {
        note.state = "acknowledged";
        note.acknowledgedAt = new Date().toISOString();
        hooks.changed(run);
        fireFactory("factory-inbox-changed");
      }
      return { ...run };
    }
    case "create_note_draft": {
      const refuse = new URLSearchParams(location.search).get("runNotesRefuse");
      if (refuse) return Promise.reject(refuse);
      const run = runs.find((r) => r.id === a.runId);
      if (!run) return Promise.reject("run_not_found");
      const note = (run.agentNotes ?? []).find((n: Run) => n.id === a.noteId);
      if (!note) return Promise.reject("unknown_note");
      if (note.draftId) return Promise.reject("note_has_draft");
      const line = String(note.text).split("\n").map((l) => l.trim()).find(Boolean) ?? "";
      const draft = hooks.createDraft(line.slice(0, 80), note.text);
      note.acknowledgedAt ??= new Date().toISOString();
      note.state = "acknowledged";
      note.draftId = draft.id;
      if (run.id.startsWith("run-")) note.changeRequestFeatureId = "f3";
      hooks.changed(run);
      fireFactory("factory-inbox-changed");
      return { ...run };
    }
    case "decide_follow_up": {
      const refuse = new URLSearchParams(location.search).get("runNotesRefuse");
      if (refuse) return Promise.reject(refuse);
      const run = runs.find((r) => r.id === a.runId);
      if (!run) return Promise.reject("run_not_found");
      const followUp = (run.followUps ?? []).find((f: Run) => f.id === a.followUpId);
      if (!followUp) return Promise.reject("unknown_follow_up");
      if (followUp.state !== "proposed") return Promise.reject("follow_up_decided");
      followUp.decidedAt = new Date().toISOString();
      if (a.decision === "accept") {
        const draft = hooks.createDraft(followUp.title, followUp.description);
        followUp.state = "accepted";
        followUp.draftId = draft.id;
        // RNF-FR-GWOJ: a run of a Factory item makes a change request of its feature.
        if (run.id.startsWith("run-")) followUp.changeRequestFeatureId = "f3";
      } else {
        followUp.state = "dismissed";
      }
      hooks.changed(run);
      fireFactory("factory-inbox-changed");
      return { ...run };
    }

    case "read_proof": {
      const run = runs.find((r) => r.id === a.runId);
      if (!run) return Promise.reject("run_not_found");
      if (run.proof?.state !== "saved") return Promise.reject("proof_not_saved");
      return { html: PROOF_PAGE, size: PROOF_PAGE.length, runId: run.id, runName: "Tokenize card numbers" };
    }
    case "read_draft_proof": {
      const refuse = new URLSearchParams(location.search).get("proofRefuse");
      if (refuse) return Promise.reject(refuse);
      return { html: PROOF_PAGE, size: PROOF_PAGE.length, runId: "run-t1", runName: "Tokenize card numbers" };
    }
    case "get_draft_proof_status": {
      const run = runs.find((r) => r.proof?.draftId === a.draftId && r.proof.state === "saved");
      const fallback = a.draftId === "d-proof" ? "making" : run || a.draftId === "d-1" ? "saved" : "none";
      return proofStatus(a.draftId, run?.id ?? "run-t1", fallback);
    }
    case "get_change_proof_status":
      return proofStatus("d-1", "run-t1", "saved");
    case "restart_proof_step": {
      const run = runs.find((r) => r.id === a.runId);
      if (!run) return Promise.reject("run_not_found");
      if (run.proof?.state !== "missing") return Promise.reject("proof_not_missing");
      proofMissing = false;
      run.proof = { state: "running", draftId: run.proof.draftId };
      return { ...run };
    }
    default:
      return NOT_HANDLED;
  }
}
