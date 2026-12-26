/**
 * The steps of a diagram, and what an edit changes in them
 * (`DCR-draft-change-review.md` DCR-FR-GNJA, DCR-FR-KDBG, DCR-FR-ICVH).
 *
 * A step of a Mermaid flowchart is a node, by its id. A step of a CALM diagram
 * is a node, by its `unique-id`. The review marks the steps in the drawing, and
 * the card of the Dashboard shows the counts (`DCC-decision-cards.md`
 * DCC-FR-UFFJ). This module reads text alone and draws nothing.
 */
import { buildGraph } from "../calm/graph";
import { parseCalm } from "../calm/parse";
import { checkReferences } from "../calm/references";
import { diagramChangeOf, type DiagramChange } from "../components/DraftDiscussion/diagramFence";
import type { DiagramKind } from "../components/diagramKind";
import { readFlowchart } from "./flowchartSource";

/** One step, as a comment names it (CMS-FR-HCKM). */
export interface DiagramStep {
  id: string;
  label: string;
}

/** CMS-FR-HCKM: the longest label that a comment can carry. */
export const STEP_LABEL_LIMIT = 120;

export type StepMark = "new" | "changed" | "removed";

export interface StepCounts {
  added: number;
  changed: number;
  removed: number;
}

/** What an edit does to the steps: the marks of each drawing, and their counts. */
export interface StepChange {
  /** The marks on the new diagram: `new` and `changed`. */
  proposed: ReadonlyMap<string, StepMark>;
  /** The marks on the old diagram: `changed` and `removed`. */
  current: ReadonlyMap<string, StepMark>;
  counts: StepCounts;
}

interface ReadStep extends DiagramStep {
  /** The label, the shape, and the edges, as one text to compare. */
  form: string;
}

const formOf = (label: string, shape: string, edges: readonly string[] = []) =>
  JSON.stringify([label, shape, [...edges].sort()]);

/** The edges at each step, each as one text. An edge counts at both of its ends. */
class Edges {
  private readonly at = new Map<string, string[]>();

  add(step: string, edge: readonly unknown[]): void {
    this.at.set(step, [...(this.at.get(step) ?? []), JSON.stringify(edge)]);
  }

  join(from: string, to: string, ...rest: string[]): void {
    this.add(from, [from, to, ...rest]);
    if (to !== from) this.add(to, [from, to, ...rest]);
  }

  of(step: string): readonly string[] | undefined {
    return this.at.get(step);
  }
}

function flowchartSteps(source: string): Map<string, ReadStep> | null {
  const chart = readFlowchart(source);
  if (chart === null) return null;
  const edges = new Edges();
  for (const { from, to, link, label } of chart.edges) edges.join(from, to, link, label);
  return new Map(
    [...chart.nodes.values()].map(({ id, label, shape }) => [
      id,
      { id, label: label || id, form: formOf(label, shape, edges.of(id)) },
    ]),
  );
}

function calmSteps(source: string): Map<string, ReadStep> | null {
  const parsed = parseCalm(source);
  if (!parsed.ok) return null;
  try {
    if (checkReferences(parsed.document) !== null) return null;
    const graph = buildGraph(parsed.document);
    if ("state" in graph) return null;
    const edges = new Edges();
    for (const edge of graph.edges) {
      edges.join(edge.source, edge.target, edge.kind, edge.label ?? "", edge.protocol ?? "");
    }
    // The group that holds a node is a relationship too, drawn as a frame.
    for (const node of graph.nodes) {
      if (node.parent !== undefined) edges.add(node.id, ["in", node.parent]);
    }
    return new Map(
      graph.nodes.map(({ id, name, nodeType }) => [
        id,
        { id, label: name || id, form: formOf(name, nodeType, edges.of(id)) },
      ]),
    );
  } catch {
    // A document that the schema refuses can have any form. It is not compared.
    return null;
  }
}

const readSteps = (kind: DiagramKind, source: string) =>
  kind === "calm" ? calmSteps(source) : flowchartSteps(source);

/** The steps of one diagram by id, or null where its source has none that can be read. */
export function stepsOf(kind: DiagramKind, source: string): ReadonlyMap<string, DiagramStep> | null {
  return readSteps(kind, source);
}

/**
 * DCR-FR-GNJA: what an edit changes. Null for an addition, a removal, another
 * Mermaid kind, and a source that cannot be compared (DCR-FR-ICVH).
 */
export function compareSteps({ kind, oldSource, newSource }: DiagramChange): StepChange | null {
  if (oldSource === null || newSource === null) return null;
  const before = readSteps(kind, oldSource);
  const after = before && readSteps(kind, newSource);
  if (!before || !after) return null;
  const proposed = new Map<string, StepMark>();
  const current = new Map<string, StepMark>();
  for (const step of after.values()) {
    const old = before.get(step.id);
    if (!old) {
      proposed.set(step.id, "new");
    } else if (old.form !== step.form) {
      proposed.set(step.id, "changed");
      current.set(step.id, "changed");
    }
  }
  for (const id of before.keys()) if (!after.has(id)) current.set(id, "removed");
  const count = (marks: ReadonlyMap<string, StepMark>, mark: StepMark) =>
    [...marks.values()].filter((m) => m === mark).length;
  return {
    proposed,
    current,
    counts: {
      added: count(proposed, "new"),
      changed: count(proposed, "changed"),
      removed: count(current, "removed"),
    },
  };
}

/**
 * The counts of an edit from the text of its hunk: `before` and `after` as
 * `ProposalHunk` holds them, each the whole fence, or the whole of an
 * Architecture file. Null where the steps cannot be compared.
 */
export function diagramStepCounts(
  before: string | null | undefined,
  after: string | null | undefined,
): StepCounts | null {
  if (!before || !after) return null;
  return compareSteps(diagramChangeOf({ kind: "replace", before, after }))?.counts ?? null;
}

/** DCR-FR-ICVH: what stands where no step can be named. */
export const DIAGRAM_EDIT = "Diagram edit";

/** DCR-FR-KDBG: the counts in words, such as `2 steps new, 3 changed`. */
export function stepCountWords(counts: StepCounts | null): string {
  if (counts === null) return DIAGRAM_EDIT;
  const parts = [
    { n: counts.added, word: "new" },
    { n: counts.changed, word: "changed" },
    { n: counts.removed, word: "removed" },
  ].filter(({ n }) => n > 0);
  if (parts.length === 0) return DIAGRAM_EDIT;
  return parts
    .map(({ n, word }, at) => (at === 0 ? `${n} ${n === 1 ? "step" : "steps"} ${word}` : `${n} ${word}`))
    .join(", ");
}
