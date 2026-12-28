/**
 * The decomposition badges of a Tasks panel row (`DRP-tasks-panel.md`
 * DRP-FR-KAWD, DRP-FR-IAWQ, DRP-FR-AOLJ, DRP-FR-NOXB, DRP-FR-RUVR).
 *
 * Neither badge is a control. Each states its fact in words on hover and to
 * assistive technology, and neither changes the row's order or filter.
 */
import { sequenceLabel, supersededLabel } from "../types";
import type { TaskSummary } from "../types";

/** DRP-FR-IAWQ: the original task's current name, else the stored name. */
export function originalNameOf(
  task: TaskSummary,
  tasksByFolder: Map<string, TaskSummary[]>,
): string {
  const sequence = task.sequence;
  if (!sequence) return "";
  for (const list of tasksByFolder.values()) {
    const found = list.find((d) => d.id === sequence.originalDraftId);
    if (found) return found.name;
  }
  return sequence.originalName;
}

/** DRP-FR-RUVR: the accessible-name suffix of the two facts. */
export function decompositionSuffix(task: TaskSummary): string {
  const part = task.sequence
    ? `, part ${task.sequence.position} of ${task.sequence.total}`
    : "";
  return `${part}${task.superseded ? ", superseded" : ""}`;
}

/** DRP-FR-KAWD: the sequence badge, in the style of the publication marker. */
export function SequenceBadge({ task, originalName }: { task: TaskSummary; originalName: string }) {
  if (!task.sequence) return null;
  const label = sequenceLabel(task.sequence, originalName);
  return (
    <span
      className="tasks-tree__badge tasks-tree__sequence"
      data-testid="task-sequence-marker"
      title={label}
      aria-label={label}
    >
      Part {task.sequence.position} of {task.sequence.total}
    </span>
  );
}

/** DRP-FR-AOLJ / DRP-FR-NOXB: the superseded marker, on every status. */
export function SupersededBadge({ task }: { task: TaskSummary }) {
  if (!task.superseded) return null;
  const label = supersededLabel(task.superseded);
  return (
    <span
      className="tasks-tree__badge"
      data-testid="task-superseded-marker"
      title={label}
      aria-label={label}
    >
      Superseded
    </span>
  );
}
