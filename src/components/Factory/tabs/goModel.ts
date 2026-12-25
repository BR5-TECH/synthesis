/**
 * The pure parts of a Go (`BTD-batch-decision.md`): the summary in words, what
 * a cleared row takes with it, the Starts cell, and the lines of what the Go
 * leaves out. It counts what the preview of the backend names, and decides no
 * rule itself.
 */
import type { FactoryPlan } from "../../../state/factoryPlan";
import { featureOf } from "../../../state/factoryPlan";
import type { GoCreates, GoLeftOutReason, GoPreview, GoSeen } from "../../../types";

const count = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

/** One row of the change request table, under the feature that holds it. */
export interface GoRow {
  id: string;
  featureId: string | null;
  creates: GoCreates | null;
}

/** BTD-FR-LYVK: the rows of the preview: each thing that the author saw and that is no feature. */
export function goRows(preview: GoPreview, plan: FactoryPlan | null, features: ReadonlySet<string>): GoRow[] {
  return preview.seen
    .filter((s) => !features.has(s.id))
    .map((s) => {
      const creates = preview.creates.find((c) => c.id === s.id) ?? null;
      const inPlan = plan ? featureOf(plan, s.id) : null;
      return { id: s.id, featureId: creates?.featureId ?? (inPlan && features.has(inPlan) ? inPlan : null), creates };
    });
}

/** The features of the preview: a feature of the plan, or the one that a package makes. */
export function goFeatures(preview: GoPreview, plan: FactoryPlan | null): Set<string> {
  const made = new Set(preview.creates.map((c) => c.featureId));
  return new Set(
    preview.seen.map((s) => s.id).filter((id) => made.has(id) || plan?.byId.get(id)?.kind === "feature"),
  );
}

/**
 * BTD-FR-SKQS: clear or select a row. A change request with no task that waits
 * for a cleared one has no order without it, so it is cleared too. A selected
 * one selects what it waits for.
 */
export function toggleRow(cleared: ReadonlySet<string>, id: string, creates: readonly GoCreates[]): Set<string> {
  const next = new Set(cleared);
  const clear = !cleared.has(id);
  const visit = (at: string) => {
    if (next.has(at) === clear) return;
    if (clear) next.add(at);
    else next.delete(at);
    const linked = clear
      ? creates.filter((c) => c.after.includes(at)).map((c) => c.id)
      : (creates.find((c) => c.id === at)?.after ?? []).filter((a) => creates.some((c) => c.id === a));
    linked.forEach(visit);
  };
  visit(id);
  return next;
}

/** FOR-FR-LPUN: what the Go names as seen: no cleared row, and no feature with none left. */
export function seenOf(preview: GoPreview, rows: readonly GoRow[], cleared: ReadonlySet<string>, features: ReadonlySet<string>): GoSeen[] {
  const kept = rows.filter((r) => !cleared.has(r.id));
  const held = new Set(kept.map((r) => r.featureId));
  const ids = new Set(kept.map((r) => r.id));
  return preview.seen.filter((s) => (features.has(s.id) ? held.has(s.id) : ids.has(s.id)));
}

/** BTD-FR-MICJ: the Starts cell of a row that waits for a parallel slot. */
const FREE_SLOT = "when a slot is free";

/** BTD-FR-UXFX: what the Go does, in words. */
export function summaryLine(
  preview: GoPreview,
  seen: readonly GoSeen[],
  features: ReadonlySet<string>,
  starts: ReadonlyMap<string, string>,
): string {
  const ids = new Set(seen.map((s) => s.id));
  const approves = preview.approves.filter((id) => ids.has(id));
  const ofFeatures = approves.filter((id) => features.has(id)).length;
  const ofRows = approves.length - ofFeatures;
  const approved = [
    ofFeatures > 0 ? count(ofFeatures, "feature") : null,
    ofRows > 0 ? count(ofRows, "change request") : null,
  ].filter((p) => p !== null);
  const creates = preview.creates.filter((c) => ids.has(c.id)).length;
  const cells = [...starts].filter(([id]) => ids.has(id)).map(([, cell]) => cell);
  const now = cells.filter((cell) => cell === "now").length;
  const later = cells.filter((cell) => cell === FREE_SLOT).length;
  const parts = [
    approved.length > 0 ? `approves ${approved.join(" and ")}` : null,
    creates > 0 ? `creates ${count(creates, "task")}` : null,
    now > 0 ? `starts ${now} now` : null,
    later > 0 ? `starts ${later} ${FREE_SLOT}` : null,
  ].filter((p) => p !== null);
  if (parts.length === 0) return "Nothing starts now.";
  const text = parts.join(", ");
  return `${text[0].toUpperCase()}${text.slice(1)}.`;
}

/** BTD-FR-MICJ: when a row starts. */
export function goStarts(
  preview: GoPreview,
  rows: readonly GoRow[],
  held: ReadonlySet<string>,
  free: number | null,
): Map<string, string> {
  const cells = new Map<string, string>();
  let starting = 0;
  for (const { id } of rows) {
    const on = preview.waits.find((w) => w.id === id)?.on ?? [];
    const wait = on.find((w) => w.kind !== "author");
    // FOR-FR-URID: a nearer level holds, so the author starts it, also after its waits.
    const yours = on.some((w) => w.kind === "author") ? "when you start it" : null;
    if (wait) {
      const after = wait.kind === "item" ? `after ${wait.label} merges` : `after ${wait.label} closes`;
      cells.set(id, yours ? `${after}, ${yours}` : after);
    } else if (yours) cells.set(id, yours);
    else if (held.has(id)) cells.set(id, "held");
    else {
      starting += 1;
      cells.set(id, free !== null && starting > free ? FREE_SLOT : "now");
    }
  }
  return cells;
}

const LEFT_OUT: Readonly<Record<GoLeftOutReason, (n: number) => string>> = {
  shelved: (n) => `${n} on the shelf`,
  no_change_request: (n) => `${n} ${n === 1 ? "has" : "have"} no change request yet`,
  delivered_outside: (n) => `${n} done outside the Factory`,
  finished: (n) => `${n} finished`,
};

/** BTD-FR-HPYA: one line for each reason, with the ids behind it. */
export function leftOutLines(preview: GoPreview): { reason: GoLeftOutReason; line: string; ids: string[] }[] {
  return (Object.keys(LEFT_OUT) as GoLeftOutReason[]).flatMap((reason) => {
    const ids = preview.leftOut.filter((l) => l.reason === reason).map((l) => l.id);
    return ids.length > 0 ? [{ reason, line: LEFT_OUT[reason](ids.length), ids }] : [];
  });
}

/** BTD-FR-FWGD: the ids that the author saw differently, or that are new. */
export function changedIds(before: readonly GoSeen[], after: readonly GoSeen[]): Set<string> {
  const held = new Map(before.map((s) => [s.id, s.fingerprint]));
  return new Set(after.filter((s) => held.get(s.id) !== s.fingerprint).map((s) => s.id));
}
