/*
 * The rows, the outline and the detail of a run's log
 * (GRS-graduation-run-log-storage.md), for UI auditing only, and the seeded run
 * `rl-merge`: a merge run on its second pass with steps, calls of each outcome,
 * a subagent, protocol events, and a call that runs.
 *
 * The backend joins a call to its result in `graduation/logs/rows.rs`. Here a
 * record holds its whole call, so the mock only selects and pages.
 *
 *   window.__endRunningCall("exit 1")       end the call that runs
 *   window.__growRunLog(2000)               append that many calls
 *   window.__appendRunLogMessage("text")    append a message
 */

type Fields = Record<string, any>;

export interface LogSeed {
  sequence: number;
  at: string;
  phaseId: string;
  pass: number | null;
  kind: string;
  summary: string;
  /** The row of a call, and what the detail read answers for it. */
  call?: Fields;
  detail?: Fields;
  parent?: number;
  updatedSequence?: number;
}

const RUN = "rl-merge";
const at = (secondsAgo: number) =>
  new Date(Date.now() - secondsAgo * 1000).toISOString().slice(0, 19) + "Z";
const PROTOCOL = ["diagnostic", "usage", "started"];

const text = (value: string | null | undefined, cut = false) =>
  value == null ? null : { text: value, cut };

/** The seeds of the run, in the order in which they were written. */
export function runLogSeeds(): LogSeed[] {
  const out: LogSeed[] = [];
  let pass = 1;
  const add = (ago: number, kind: string, summary: string, more: Partial<LogSeed> = {}) => {
    const sequence = out.length + 1;
    out.push({ sequence, at: at(ago), phaseId: "working", pass, kind, summary, ...more });
    return sequence;
  };
  const call = (ago: number, took: number | null, of: Fields, detail: Fields = {}, parent?: number) =>
    add(ago, "tool_call", `${of.tool}(${of.target ?? ""})`, {
      parent,
      call: {
        title: null, target: null, exitCode: null, added: null, removed: null, childCount: 0, detail: "kept",
        outcome: of.tool === "Bash" ? "finished" : "ok",
        endedAt: took === null ? null : at(ago - took),
        ...of,
      },
      detail: { input: text(of.target), output: text(""), patch: null, ...detail },
    });
  const plan = (ago: number, steps: Array<[string, string, number]>) =>
    add(ago, "milestone", JSON.stringify({
      event: "milestones", schema: 2, revision: 1, plan_change: null, now: null,
      milestones: steps.map(([title, status, since]) => ({ title, status, since: at(since), items: [] })),
    }));

  plan(4680, [["Merge the work stream", "in_progress", 4680]]);
  add(4670, "message", "Factory tweaks is one stream on top of main. Merging it and checking for conflicts.");
  call(4660, 2, { tool: "Bash", title: "Merge the stream", target: "git merge --no-ff factory-tweaks" }, { output: text("Automatic merge went well") });
  plan(3000, [["Merge the work stream", "done", 3240]]);

  pass = 2;
  const S = ["Inspect the current merge", "Run spec-check on the specification", "Run the full check suite", "Update the reconciliation record"];
  add(2722, "started", "session started · model m · 24 tools");
  add(2721, "message", "Starting from the review finding. Reading the merge and the files it changed.");
  plan(2720, [[S[0], "in_progress", 2720], [S[1], "pending", 2720], [S[2], "pending", 2720], [S[3], "pending", 2720]]);
  call(2715, 0, { tool: "Bash", title: "List changed paths", target: "git diff --stat main...HEAD" }, { output: text("7 paths changed") });
  call(2700, 0, { tool: "Read", target: "specifications/core/FOR-factory-orchestrator.md" }, { output: text("# Factory orchestrator") });
  const agent = call(2690, 60, { tool: "Agent", title: "Read the store", target: "Explore", childCount: 3 }, { input: text("Read the store and report each state."), output: text("The store holds one row for each work item.") });
  add(2688, "message", "Reading the store.", { parent: agent });
  call(2686, 1, { tool: "Bash", target: "grep -rn 'set_state' src-tauri/src/factory | head -40" }, { output: text("store.rs:40: self.set_state(id, State::Running)?;") }, agent);
  call(2660, 0, { tool: "Read", target: "src-tauri/src/factory/orchestrator/store.rs", outcome: "failed" }, { output: text("File does not exist.") }, agent);
  call(2600, 0, { tool: "Edit", target: "src-tauri/src/factory/error.rs", added: 4, removed: 1 }, {
    patch: { cut: false, lines: [
      { kind: "hunk", old: null, new: null, text: "@@ -38,4 +38,7 @@" },
      { kind: "context", old: 38, new: 38, text: "pub fn resume(&mut self, id: ItemId) -> Result<()> {" },
      { kind: "del", old: 39, new: null, text: "    self.set_state(id, State::Running)?;" },
      { kind: "add", old: null, new: 39, text: "    // An item at a gate waits for the author." },
      { kind: "add", old: null, new: 40, text: "    if item.state != State::AtGate {" },
      { kind: "add", old: null, new: 41, text: "        self.set_state(id, State::Running)?;" },
      { kind: "add", old: null, new: 42, text: "    }" },
      { kind: "context", old: 40, new: 43, text: "}" },
    ] },
  });
  plan(2590, [[S[0], "done", 2590], [S[1], "in_progress", 2580], [S[2], "pending", 2720], [S[3], "pending", 2720]]);
  add(2578, "message", "Checking the specification against the merged code.");
  call(2576, 308, { tool: "Bash", title: "Run spec-check", target: "spec-check specifications/core/FOR-factory-orchestrator.md" });
  plan(2246, [[S[0], "done", 2590], [S[1], "done", 2270], [S[2], "in_progress", 2245], [S[3], "pending", 2720]]);
  add(2240, "message", "The specification is clean. Running the Rust checks first.");
  call(2238, 3, { tool: "Bash", title: "Check formatting", target: "cargo fmt --check" });
  call(2230, 110, { tool: "Bash", title: "Lint the workspace", target: "cargo clippy --workspace" });
  call(2115, 945, { tool: "Bash", title: "Run the Rust tests", target: "cargo test --workspace" });
  add(1168, "message", "Checks so far pass. Next I'm running the frontend tests.");
  add(1167, "diagnostic", "system · task_started");
  call(1166, 875, { tool: "Bash", title: "Run the frontend tests", target: "timeout 1750 pnpm test 2>&1 | tee .synthesis-checks/logs/pnpm-test.log", outcome: "failed", exitCode: 1 }, {
    input: text("set -o pipefail; timeout 1750 pnpm test 2>&1 | tee .synthesis-checks/logs/pnpm-test.log | tail -40"),
    output: text("\u001b[31mFAIL\u001b[39m  src/components/Editor/useHunkPlacement.diagram.test.tsx\nError: Test timed out in 5000ms."),
  });
  add(291, "diagnostic", "system · task_notification");
  call(290, 0, { tool: "Bash", title: "Find the failure", target: "grep -n \"FAIL\\|Error\\|timed out\" .synthesis-checks/logs/pnpm-test.log | head -10" }, { output: text("FAIL  src/components/Editor/useHunkPlacement.diagram.test.tsx") });
  call(288, 6, { tool: "Bash", target: "pnpm exec vitest run src/components/Editor/useHunkPlacement.diagram.test.tsx" });
  add(284, "diagnostic", "system · thinking_tokens");
  add(283, "error", "The service did not answer. Trying again.");
  add(282, "message", "The failure was a 5 s timeout under full-run load. The test file isn't in the merge, and it passes alone.\n\nI'm running the full suite again so the record shows a clean pass.");
  call(280, null, { tool: "Bash", title: "Run the frontend tests again", target: "pnpm test", outcome: "running" }, { output: null });
  return out;
}

/** The run of the log, made from the seeded merge run. */
export function runLogRun(merge: Fields): Fields {
  const run = structuredClone(merge);
  run.id = RUN;
  run.input.draftName = "Merge Factory tweaks";
  run.merge.name = "Merge Factory tweaks";
  run.checkpoint = { ...run.checkpoint, pass: 2, passLimit: 5 };
  run.liveTurn = { turnKind: "merge_work", steerable: false, backend: { kind: "cli", vendor: "claude_code" } };
  run.updatedAt = at(0);
  run.observability.stageHistory = [
    { from: "queued", to: "working", pass: 1, at: at(4680), reason: "work_started" },
    { from: "working", to: "review", pass: 1, at: at(3000), reason: "review_started" },
    { from: "review", to: "working", pass: 2, at: at(2722), reason: "review_revision" },
  ];
  return run;
}

const inScope = (seeds: LogSeed[], a: Fields) =>
  seeds.filter(
    (r) =>
      r.phaseId === a.phaseId &&
      (a.pass?.kind === "pass" ? r.pass === a.pass.pass : a.pass?.kind === "run_level" ? r.pass === null : true),
  );

interface Step {
  title: string;
  status: string;
  durationMs: number;
  activeSince: string | null;
}

/** The rows of a scope, each with its step, and the steps of its newest plan. */
function fold(records: LogSeed[]) {
  const steps = new Map<string, Step>();
  let current: string | null = null;
  const rows: Fields[] = [];
  for (const r of records) {
    if (r.kind === "milestone") {
      for (const m of JSON.parse(r.summary).milestones as Fields[]) {
        const step = steps.get(m.title) ?? { title: m.title, status: "pending", durationMs: 0, activeSince: null };
        if (m.status === "in_progress") {
          step.activeSince ??= m.since;
          current = m.title;
        } else if (step.activeSince) {
          step.durationMs += Date.parse(m.since) - Date.parse(step.activeSince);
          step.activeSince = null;
        }
        step.status = m.status;
        steps.set(m.title, step);
      }
      continue;
    }
    const parent = records.find((other) => other.sequence === r.parent);
    rows.push({
      sequence: r.sequence,
      updatedSequence: r.updatedSequence ?? r.sequence,
      at: r.at,
      type: r.call ? "call" : r.kind === "message" ? "message" : PROTOCOL.includes(r.kind) ? "protocol" : "event",
      kind: r.kind,
      text: r.summary,
      step: parent ? (rows.find((row) => row.sequence === parent.sequence)?.step ?? null) : current,
      parent: parent ? { sequence: parent.sequence, label: parent.call?.title ?? "" } : null,
      call: r.call ?? null,
    });
  }
  return { rows, steps: [...steps.values()] };
}

const head = (a: Fields) => ({ runId: a.runId, phaseId: a.phaseId, scope: a.pass });

export function readRows(seeds: LogSeed[], a: Fields) {
  const { rows } = fold(inScope(seeds, a));
  const query = String(a.query ?? "").trim().toLowerCase();
  const narrowed = query !== "" || a.filter !== "all";
  const bad = (row: Fields) =>
    row.call ? ["failed", "stopped", "no_result"].includes(row.call.outcome) : ["error", "retry"].includes(row.kind);
  const keeps: Record<string, (row: Fields) => boolean> = {
    all: () => true,
    messages: (row) => row.type === "message",
    calls: (row) => row.type === "call",
    problems: bad,
  };
  const matched = rows.filter((row) => {
    if (row.type === "protocol" && (a.filter !== "all" || !a.protocol)) return false;
    if (a.parent != null ? row.parent?.sequence !== a.parent : !narrowed && row.parent) return false;
    const shown = row.call ? [row.call.tool, row.call.title, row.call.target] : [row.text, row.kind];
    return keeps[a.filter](row) && shown.join("\n").toLowerCase().includes(query);
  });
  const limit = Number(a.limit ?? 200);
  const latestSequence = seeds.length === 0 ? 0 : Math.max(...seeds.map((r) => r.updatedSequence ?? r.sequence));
  const window =
    a.cursor?.direction === "after"
      ? matched.filter((row) => row.updatedSequence > a.cursor.sequence)
      : matched.filter((row) => !a.cursor || row.sequence < a.cursor.sequence).slice(-limit);
  const oldestReached = window.length === 0 || window[0].sequence === matched[0]?.sequence;
  return {
    ...head(a),
    rows: structuredClone(window),
    olderCursor: oldestReached
      ? null
      : { runId: a.runId, stream: "activity", direction: "before", sequence: window[0].sequence },
    matchedTotal: matched.length,
    nextAfter: latestSequence,
    oldestReached,
    latestSequence,
    status: rows.length === 0 ? "empty" : "available",
    search: query === "" ? "not_requested" : matched.length > 0 ? "matched" : "search_no_match",
    failure: null,
  };
}

export function readOutline(seeds: LogSeed[], a: Fields) {
  const records = inScope(seeds, a);
  const { rows, steps } = fold(records);
  const own = rows.filter((row) => !row.parent && row.type !== "protocol");
  const facts = (title: string | null) => {
    const held = own.filter((row) => row.step === title);
    return {
      callCount: held.filter((row) => row.call).length,
      firstSequence: held[0]?.sequence ?? null,
    };
  };
  const before = facts(null);
  return {
    ...head(a),
    startedAt: records[0]?.at ?? null,
    endedAt: records.map((r) => (r.call?.endedAt > r.at ? r.call?.endedAt : r.at)).sort().pop() ?? null,
    steps: [
      ...(steps.length > 0 && before.firstSequence !== null
        ? [{ title: null, status: "done", durationMs: 0, activeSince: null, ...before }]
        : []),
      ...steps.map((step) => ({ ...step, ...facts(step.title) })),
    ],
    spans: own
      .filter((row) => row.call)
      .map((row) => ({
        sequence: row.sequence, step: row.step, tool: row.call.tool, title: row.call.title,
        target: row.call.target, outcome: row.call.outcome, exitCode: row.call.exitCode, startedAt: row.at, endedAt: row.call.endedAt,
      })),
    live: rows.length > 0 && a.pass?.pass === 2,
    protocolCount: rows.filter((row) => row.type === "protocol").length,
    latestSequence: seeds.length,
    status: records.length === 0 ? "empty" : "available",
    failure: null,
  };
}

export function readCallDetail(seeds: LogSeed[], a: Fields) {
  const record = seeds.find((r) => r.sequence === a.sequence);
  // eslint-disable-next-line no-throw-literal
  if (!record?.call) throw "unknown_call";
  return { sequence: a.sequence, state: record.detail ? "kept" : "none", ...record.detail };
}

/** The hooks of this file's header, over the seeds that the mock holds. */
export function installRunLogHooks(seeds: LogSeed[], grown: () => void) {
  const hooks = globalThis as Record<string, unknown>;
  const next = () => Math.max(...seeds.map((r) => r.updatedSequence ?? r.sequence)) + 1;
  const push = (kind: string, summary: string, more: Partial<LogSeed> = {}) =>
    seeds.push({ sequence: next(), at: at(0), phaseId: "working", pass: 2, kind, summary, ...more });
  hooks.__appendRunLogMessage = (summary: string) => {
    push("message", summary);
    grown();
  };
  hooks.__endRunningCall = (outcome = "finished") => {
    const running = seeds.find((r) => r.call?.outcome === "running");
    if (!running?.call) return;
    const exit = /^exit (\d+)$/.exec(outcome);
    Object.assign(running.call, {
      outcome: exit ? "failed" : outcome,
      exitCode: exit ? Number(exit[1]) : null,
      endedAt: at(0),
    });
    running.detail = { ...running.detail, output: text("Test Files  1 passed (1)") };
    running.updatedSequence = next();
    grown();
  };
  hooks.__growRunLog = (count: number) => {
    for (let n = 0; n < count; n += 1) {
      push("tool_call", "", {
        call: {
          tool: "Read", title: null, target: `src/file-${n}.ts`, outcome: "ok", exitCode: null,
          added: null, removed: null, endedAt: at(0), childCount: 0, detail: "none",
        },
      });
    }
    grown();
  };
}
