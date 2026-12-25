/**
 * The pure parts of the Factory discussion column (`FFL-factory-floor.md`):
 * the role slot of a surface, the header words, the composer placeholder, the
 * words of a queue proposal card, and the comments that report a pause.
 */
import type { FactoryPlan } from "../../../state/factoryPlan";
import type {
  Comment,
  FactorySeesEntry,
  FactorySurface,
  MapPlanProposal,
  QueueChange,
  QueuePreview,
  QueueStep,
} from "../../../types";

export type FactorySlot = "floor" | "planning" | "reconcile";

/** FDS-FR-LRPH: the role slot that answers a surface. */
export function slotOf(surface: FactorySurface): FactorySlot {
  switch (surface) {
    case "roadmap":
    case "feature":
    case "change_request":
      return "planning";
    case "reconcile":
      return "reconcile";
    default:
      return "floor";
  }
}

/** FFL-FR-KFHW: the words of the role of a slot. */
export const ROLE_WORDS: Readonly<Record<FactorySlot, string>> = {
  floor: "Factory",
  planning: "Planning",
  reconcile: "Reconcile",
};

/** FFL-FR-AUNT: the composer placeholder of a surface. */
export function askAbout(subject: string): string {
  return `Ask about ${subject}`;
}

/** FFL-FR-MSIG: the chip that always ends the Sees line. */
export const ISOLATION_LABEL = "no source code";

/** FFL-FR-FKUE: the kinds of a Sees entry that open a surface on activation. */
const OPENABLE = new Set(["item", "run", "feature", "hld"]);

export function opensEntry(entry: FactorySeesEntry): boolean {
  return entry.ref !== null && entry.ref !== "" && OPENABLE.has(entry.kind);
}

/** FFL-FR-UJEJ: the line of a plan proposal row for a new feature, task, or defect. */
export const PROPOSED_LINE = "Accept adds it as proposed. It still needs approval before a run.";

/** The plan item types that FFL-FR-UJEJ names. */
const NEW_ITEM_TYPES = new Set(["feature", "task", "defect", "bug"]);

/** FFL-FR-UJEJ: whether a plan proposal adds a feature, a task, or a defect. */
export function addsPlanItem(proposal: MapPlanProposal): boolean {
  return proposal.rows.some(
    (row) => row.kind === "create_issue" && NEW_ITEM_TYPES.has((row.fields.type ?? "feature").toLowerCase()),
  );
}

/** The plan proposals that one comment carries, by their attachment. */
export function planProposalIds(comment: Comment): string[] {
  return comment.attachments.flatMap((a) => (a.kind === "mapPlanProposal" ? [a.proposalId] : []));
}

/** FFL-FR-OWSW: the tool of a Factory agent that pauses new runs (FDS-FR-WMIP). */
export const PAUSE_TOOL = "pause_factory_runs";

/** FFL-FR-OWSW: an agent comment that reports a pause of new runs. */
export function reportsPause(comment: Comment): boolean {
  if (comment.author.kind !== "agent") return false;
  return (comment.toolCalls ?? []).some((call) => call.tool === PAUSE_TOOL && call.state === "done");
}

/** FFL-FR-OWSW: who paused, in words. */
export function pausedBy(comment: Comment): string {
  return comment.author.kind === "agent" ? `@${comment.author.handle}` : "the Factory Floor";
}

type Label = (itemId: string) => string;

function stepTitle(step: QueueStep, label: Label): string {
  switch (step.kind) {
    case "add_edge":
      return `Add edge ${label(step.from)} → ${label(step.to)}`;
    case "remove_edge":
      return `Remove edge ${label(step.from)} → ${label(step.to)}`;
    case "add_external_blocker":
      return `Make ${label(step.itemId)} wait for another project`;
    case "remove_external_blocker":
      return `End the wait of ${label(step.itemId)} for another project`;
    case "set_priority":
      return `Set ${label(step.itemId)} to priority ${step.priority}`;
    case "set_release":
      return step.release ? `Put ${label(step.itemId)} in release ${step.release}` : `Take ${label(step.itemId)} out of its release`;
    case "move":
      return `Move ${label(step.itemId)} to ${label(step.containerId)}`;
  }
}

/** FFL-FR-KHTZ: the title that names the change of a queue proposal. */
export function changeTitle(change: QueueChange, label: Label): string {
  if (change.length === 0) return "No change";
  const first = stepTitle(change[0], label);
  return change.length === 1 ? first : `${first} and ${change.length - 1} more`;
}

/** The items that a step names. */
function itemsOf(step: QueueStep): string[] {
  switch (step.kind) {
    case "add_edge":
    case "remove_edge":
      return [step.from, step.to];
    default:
      return [step.itemId];
  }
}

/** FFL-FR-KHTZ: the one line of the edges, the priority, and the areas. */
export function changeFacts(change: QueueChange, label: Label, plan: FactoryPlan | null): string {
  const edges = change.flatMap((s) =>
    s.kind === "add_edge"
      ? [`edge ${label(s.from)} → ${label(s.to)}`]
      : s.kind === "remove_edge"
        ? [`no edge ${label(s.from)} → ${label(s.to)}`]
        : [],
  );
  const priorities = change.flatMap((s) => (s.kind === "set_priority" ? [`priority ${s.priority}`] : []));
  const areas = new Set<string>();
  for (const id of change.flatMap(itemsOf)) {
    for (const path of plan?.byId.get(id)?.footprint ?? []) areas.add(path);
  }
  return [
    edges.length > 0 ? edges.join(", ") : "no edge change",
    priorities.length > 0 ? priorities.join(", ") : "priority unchanged",
    areas.size > 0 ? `areas: ${[...areas].join(", ")}` : "areas: none named",
  ].join(" · ");
}

/** FFL-FR-AQVJ: the effect of a queue change, in words. */
export function previewLines(preview: QueuePreview, label: Label): string[] {
  const lines = [`New order: ${preview.order.map(label).join(", ") || "no task"}.`];
  if (preview.addedOverlaps.length === 0) lines.push("No new overlap.");
  for (const o of preview.addedOverlaps) {
    lines.push(`New overlap: ${label(o.items[0])} and ${label(o.items[1])} both change ${o.paths.join(", ")}.`);
  }
  if (preview.approvalsReset.length > 0) {
    lines.push(`Approval goes back to proposed for ${preview.approvalsReset.map(label).join(", ")}.`);
  }
  return lines;
}

/** FFL-FR-ZZHR: the refusal of a stale plan, on the card. */
export const STALE_CARD = "The plan changed after this proposal. Ask the agent for a new one.";
