/**
 * The pure parts of the Reconcile tab (`RCT-reconcile-tab.md`): the badge of a
 * finding, its summary, the rail header, the agent line, the effect of an
 * accept, the request text of **Add to HLD…**, and the line numbers of an HLD
 * hunk. Agent text and HLD text are rendered as escaped text by React.
 */
import type { FactoryItem, ProposalHunk, ReconcileFinding, ReconcileFindingKind } from "../../../types";

/** RCT-FR-UKBL: the badge words and tones of a finding kind. */
export const BADGES: Readonly<Record<ReconcileFindingKind, { words: string; tone: "ok" | "accent" | "warn" }>> = {
  in_sync: { words: "in sync", tone: "ok" },
  hld_hunk: { words: "HLD hunk", tone: "accent" },
  off_hld: { words: "off-HLD", tone: "warn" },
  changed_since_planned: { words: "stale", tone: "warn" },
};

/** RCT-FR-UKBL: the HLD feature id or the item ids of a finding. */
export function findingRef(finding: ReconcileFinding): string {
  return finding.featureId ?? (finding.itemIds.join(", ") || finding.id);
}

/** RCT-FR-UKBL: one line of summary. */
export function findingSummary(finding: ReconcileFinding, label: (id: string) => string): string {
  const items = finding.itemIds.map(label).join(", ");
  switch (finding.kind) {
    case "in_sync":
      return `${items || "The work"} matches the HLD.`;
    case "hld_hunk":
      return `The agent proposes an HLD change from ${items || "the merged work"}.`;
    case "off_hld":
      return `${items || "An item"} was built with no HLD feature.`;
    case "changed_since_planned":
      return `The HLD text changed after ${items || "the items"} were planned.`;
  }
}

/** RCT-FR-GQJW: the rail header. */
export function railHeader(findings: readonly ReconcileFinding[]): string {
  const merges = new Set(findings.flatMap((f) => f.itemIds)).size;
  if (merges === 0) return "Reconcile";
  return `Reconcile · after ${merges} ${merges === 1 ? "merge" : "merges"}`;
}

/** RCT-FR-GQJW: the line under the rail. */
export function agentLine(nickname: string | null): string {
  const who = nickname ? `@${nickname}` : "The agent of the Reconcile slot";
  return `${who} reads the HLD, the plan, the merged changes, and the run records. It only proposes.`;
}

/** RCT-FR-EOIB: the effect of an accept. */
export function effectLine(featureId: string | null, items: readonly FactoryItem[], label: (id: string) => string): string {
  const citing = featureId ? items.filter((i) => i.hld.includes(featureId)).map((i) => label(i.itemId)) : [];
  const who = citing.length === 0 ? "No plan item cites this feature." : `${citing.join(", ")} ${citing.length === 1 ? "cites" : "cite"} this feature.`;
  return `${who} An accept changes no approval and no scope.`;
}

/** RCT-FR-RWLK: the request that Add to HLD… posts. It writes nothing to the HLD. */
export function addToHldRequest(items: readonly string[]): string {
  const named = items.join(", ");
  return `${named} was built with no HLD feature. Propose an HLD feature that covers it, as a change to the HLD file. Do not write the HLD.`;
}

/** RCT-FR-IMHM: the line of an in sync finding. */
export function inSyncLine(finding: ReconcileFinding): string {
  return finding.featureId ? `${finding.featureId} matches the HLD.` : "The merged work matches the HLD.";
}

/** RCT-FR-SCBB: the line of an empty rail. */
export const AGREE_LINE = "The HLD and the delivered work agree.";

/** RCT-FR-YCKS: one line of a hunk, with its line number in the HLD file. */
export interface HunkLine {
  n: number;
  sign: "-" | "+";
  text: string;
}

/**
 * RCT-FR-YCKS: the removed and the added lines of a hunk with their line
 * numbers. `start` is the offset of the hunk in `file`, where it is placed.
 */
export function hunkLines(hunk: ProposalHunk, file: string | null, start: number | null): HunkLine[] {
  const first = file !== null && start !== null ? file.slice(0, start).split("\n").length : 1;
  const lines = (text: string | null | undefined) => (text ? text.replace(/\n$/, "").split("\n") : []);
  return [
    ...lines(hunk.before).map((text, i) => ({ n: first + i, sign: "-" as const, text })),
    ...lines(hunk.after).map((text, i) => ({ n: first + i, sign: "+" as const, text })),
  ];
}

/** RCT-FR-VAAP: a key press in a text field is the field's. */
export function inTextField(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  return target.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName);
}
