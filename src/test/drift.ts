/** Drift checks for tests (`DRF-drift-checks.md` contract surface), and a core with fixed answers. */
import type { DriftAnswerInput, DriftCheck, DriftDifference, DriftKind, DriftOutcome, DriftPart, HldEdit } from "../types";

const edit = (old: string, next: string): HldEdit => ({ path: "docs/HLD.md", heading: null, old, new: next });

export function differenceOf(id: string, kind: DriftKind, over: Partial<DriftDifference> = {}): DriftDifference {
  return {
    id,
    kind,
    question: `Question ${id}?`,
    statement: `Statement ${id}.`,
    featureIds: [],
    sides: [
      { level: "hld", path: "docs/HLD.md", line: 12, ref: "FA-1", quote: "The author merges by hand." },
      { level: "specification", path: null, line: null, ref: null, quote: null },
      { level: "code", path: "src/finish.rs", line: 8, ref: null, quote: "open_pull_request();" },
    ],
    decision: kind === "old_text" ? { name: "Pull requests", commit: "c1", at: "2026-12-01T10:00:00Z" } : null,
    answers: {
      design: { label: "Build it", consequence: "This makes one task.", edits: [], work: "Build it." },
      built: { label: "Drop it", consequence: "The sentence changes.", edits: [edit("After a ready review, the author merges the work by hand.", "After a ready review, a pull request merges the work.")], work: null },
    },
    recommended: kind === "your_call" ? null : { answer: kind === "old_text" ? "built" : "design", reason: "You asked for it." },
    state: "open",
    answer: null,
    reason: null,
    decidedAt: null,
    basis: `basis ${id}`,
    ...over,
  };
}

export const partOf = (title: string, over: Partial<DriftPart> = {}): DriftPart => ({
  title,
  featureIds: [],
  specifications: [],
  codePaths: [],
  state: "checked",
  cause: null,
  dropped: 0,
  notChecked: [],
  ...over,
});

export function checkOf(differences: DriftDifference[], over: Partial<DriftCheck["summary"]> = {}, parts: DriftPart[] = [partOf("Merges")]): DriftCheck {
  const open = (kind: DriftKind) => differences.filter((d) => d.kind === kind && d.state === "open").length;
  const checked = parts.filter((p) => p.state === "checked").length;
  return {
    summary: {
      id: "dc1",
      request: "Is the HLD still true about merges?",
      cause: "agent",
      continues: null,
      runId: "run-1",
      state: "ended",
      end: "all_checked",
      parts: { total: parts.length, checked, left: parts.length - checked },
      open: { oldText: open("old_text"), missingWork: open("missing_work"), yourCall: open("your_call") },
      toPlan: differences.filter((d) => d.state === "to_plan").length,
      startedAt: "2026-12-28T10:00:00Z",
      endedAt: "2026-12-28T10:40:00Z",
      ...over,
    },
    commit: "c9",
    parts,
    differences,
  };
}

/**
 * The commands of the core. An answer moves a difference to the state that the
 * test gives in `becomes`, so no rule of the core is copied here.
 */
export function driftCore(first: DriftCheck) {
  const core = {
    check: first,
    /** What an answered difference becomes. */
    becomes: { design: "to_plan", built: "decided", keep: "kept" } as Partial<Record<string, DriftDifference["state"]>>,
    /** The refusals of the next call, by difference. */
    refuse: {} as Record<string, { code: string; message: string }>,
    /** The state of the planned work after `plan_drift_work`. */
    planned: "planned" as DriftDifference["state"],
    change(id: string, over: Partial<DriftDifference>) {
      const { summary, parts, differences } = core.check;
      const { open: _open, toPlan: _toPlan, parts: _parts, ...rest } = summary;
      core.check = checkOf(differences.map((d) => (d.id === id ? { ...d, ...over } : d)), rest, parts);
    },
    answer(cmd: string, args: Record<string, unknown>): unknown {
      const outcome = (id: string): DriftOutcome => ({ id, result: core.refuse[id] ? "refused" : "applied", error: core.refuse[id] ?? null });
      switch (cmd) {
        case "read_drift_check":
          return core.check;
        case "decide_drift": {
          const answers = args.answers as DriftAnswerInput[];
          const out = answers.map(({ id }) => outcome(id));
          for (const { id, answer } of answers) {
            const state = core.becomes[answer];
            if (!core.refuse[id] && state) core.change(id, { state, answer, decidedAt: "2026-12-28T11:00:00Z" });
          }
          core.refuse = {};
          return out;
        }
        case "undo_drift": {
          const out = (args.ids as string[]).map(outcome);
          for (const { id, result } of out) if (result === "applied") core.change(id, { state: "open", answer: null });
          return out;
        }
        case "question_drift":
          core.change(args.id as string, { kind: "your_call" });
          return core.check;
        case "plan_drift_work": {
          const work = core.check.differences.filter((d) => d.state === "to_plan");
          for (const { id } of work) core.change(id, { state: core.planned });
          return { planned: work.length };
        }
        case "list_drift_checks":
          return { checks: [core.check.summary], specifications: [] };
        case "start_drift_check":
          return { ...core.check.summary, id: "dc2", continues: args.continues, state: "waiting" };
        default:
          return undefined;
      }
    },
  };
  return core;
}
