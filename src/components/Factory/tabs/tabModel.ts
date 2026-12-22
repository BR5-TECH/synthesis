/**
 * The pure parts that the Factory tabs share (`CRA-change-request-approval.md`,
 * `BTD-batch-decision.md`, `FRT-factory-run-tab.md`): the short label of a task,
 * its citation, the words of an agent profile, and the edges and the overlaps
 * between tasks. The order is the order of `get_factory_state`: this file
 * computes no order.
 */
import { featureOf, type FactoryPlan } from "../../../state/factoryPlan";
import type {
  FactoryItem,
  FactoryState,
  ProjectAgenticStageIntegrations,
  StageIntegration,
} from "../../../types";
import type { FlowOverlap } from "../../../types/flowPlan";

/**
 * WQU-FR-AOPS: the short label of each task and defect, `T<n>` in the order of
 * its feature. An item with no feature is labelled with its id.
 */
export function taskLabels(state: FactoryState, plan: FactoryPlan | null): Map<string, string> {
  const labels = new Map<string, string>();
  const counts = new Map<string, number>();
  for (const id of state.order) {
    const feature = plan ? featureOf(plan, id) : null;
    if (!feature) {
      labels.set(id, id);
      continue;
    }
    const n = (counts.get(feature) ?? 0) + 1;
    counts.set(feature, n);
    labels.set(id, `T${n}`);
  }
  return labels;
}

/**
 * The name of an item: its plan name, else the name of an ad-hoc item
 * (FOR-FR-VSBY, which has no plan item), else its id.
 */
export function itemName(plan: FactoryPlan | null, state: FactoryState | null, id: string): string {
  return plan?.byId.get(id)?.name ?? state?.items.find((i) => i.itemId === id)?.name ?? id;
}

/** FRT-FR-AHWO / MGD-FR-CPMO: an ad-hoc item has no HLD citation, so it shows `AH-<n>` and the mark `off-HLD`. */
export const isAdhoc = (item: FactoryItem | null | undefined): boolean => item?.kind === "adhoc";

/** The HLD citation and the short label of an item: `FA-5 T2`. An ad-hoc item has the label `AH-<n>`. */
export function citation(item: FactoryItem, label: string): string {
  return item.hld.length > 0 ? `${item.hld[0]} ${label}` : label;
}

/** The items of `state` by id. */
export function itemsById(state: FactoryState): Map<string, FactoryItem> {
  return new Map(state.items.map((i) => [i.itemId, i]));
}

/**
 * CRA-FR-MNRU: the tasks and defects of one feature, in queue order. A task or
 * a defect with no feature is its own subject, so its tab lists itself.
 */
export function tasksOf(state: FactoryState, plan: FactoryPlan | null, subjectId: string): FactoryItem[] {
  const byId = itemsById(state);
  const subject = byId.get(subjectId);
  const ordered = state.order.map((id) => byId.get(id)).filter((i): i is FactoryItem => i !== undefined);
  if (subject && subject.kind !== "feature") return [subject];
  if (!plan) return [];
  return ordered.filter((i) => featureOf(plan, i.itemId) === subjectId);
}

/** The vendor words of a stage reference. */
const VENDOR_WORDS: Readonly<Record<string, string>> = {
  claude_code: "Claude Code",
  codex: "Codex",
  opencode: "OpenCode",
};

/** The words of an agent profile: a vendor, a protocol backend, or the text as stored. */
export function profileWords(
  profile: string | null,
  integrations: ProjectAgenticStageIntegrations | null,
): string {
  if (!profile) return "not set";
  if (VENDOR_WORDS[profile]) return VENDOR_WORDS[profile];
  const backend = integrations?.backends?.find((b) => b.ref === profile);
  if (backend) return backend.name;
  // CRA-FR-KTEJ: a `<backend>:<model>` profile shows its backend, then its model.
  const [vendor, ...model] = profile.split(":");
  if (VENDOR_WORDS[vendor] && model.length > 0) return `${VENDOR_WORDS[vendor]} · ${model.join(":")}`;
  const withModel = integrations?.backends?.find((b) => profile.startsWith(`${b.ref}:`));
  if (withModel) return `${withModel.name} · ${profile.slice(withModel.ref.length + 1)}`;
  return profile;
}

/** The vendor of a profile, for the same-vendor check of CRA-FR-CSWJ. */
export function vendorOf(profile: string | null): string | null {
  if (!profile) return null;
  if (profile.startsWith("protocol:")) return profile;
  return profile.split(":")[0] ?? null;
}

/** CRA-FR-KTEJ: the profile in force for a role, and whether it is the project default. */
export interface Profile {
  ref: string | null;
  words: string;
  isDefault: boolean;
}

export function profileOf(
  item: FactoryItem,
  role: "implementation" | "review",
  integrations: ProjectAgenticStageIntegrations | null,
): Profile {
  const own = item.profiles[role];
  if (own) return { ref: own, words: profileWords(own, integrations), isDefault: false };
  const stage: StageIntegration | undefined = role === "implementation" ? integrations?.work : integrations?.review;
  const ref = stage?.vendor ?? null;
  return { ref, words: ref ? profileWords(ref, integrations) : "not resolved", isDefault: true };
}

/**
 * CRA-FR-CSWJ: the review profile uses the same vendor and model as the
 * implementation profile.
 */
export function sameReviewer(implementation: Profile, review: Profile): boolean {
  return implementation.ref !== null && implementation.ref === review.ref;
}

/** A `blocks` edge between two items. */
export interface Edge {
  from: string;
  to: string;
}

/** A dependency edge that an agent proposed and the author has not decided (CRA-FR-WGYA). */
export interface ProposedEdge extends Edge {
  proposalId: string;
}

/** CRA-FR-VPAG: the `blocks` edges of the plan between the items of `ids`. */
export function edgesAmong(plan: FactoryPlan | null, ids: readonly string[]): Edge[] {
  const set = new Set(ids);
  return (plan?.edges ?? [])
    .filter((e) => e.type === "blocks" && set.has(e.from) && set.has(e.to))
    .map((e) => ({ from: e.from, to: e.to }));
}

/** CRA-FR-WGYA: the edges that queue proposals add between the items of `ids`. */
export function proposedAmong(state: FactoryState, ids: readonly string[], known: readonly Edge[]): ProposedEdge[] {
  const set = new Set(ids);
  const has = (from: string, to: string) => known.some((e) => e.from === from && e.to === to);
  const out: ProposedEdge[] = [];
  for (const proposal of state.queueProposals) {
    for (const step of proposal.change) {
      if (step.kind !== "add_edge" || !set.has(step.from) || !set.has(step.to)) continue;
      if (has(step.from, step.to) || out.some((e) => e.from === step.from && e.to === step.to)) continue;
      out.push({ from: step.from, to: step.to, proposalId: proposal.id });
    }
  }
  return out;
}

/** An overlap between two items with no edge between them. */
export interface Overlap {
  a: string;
  b: string;
  paths: string[];
}

/**
 * CRA-FR-MNJU / BTD-FR-DASO: the overlaps between the items of `ids` with no
 * edge between them, each pair once, `a` first in queue order.
 */
export function overlapsAmong(
  overlaps: readonly FlowOverlap[],
  ids: readonly string[],
  edges: readonly Edge[],
  order: readonly string[],
): Overlap[] {
  const set = new Set(ids);
  const rank = (id: string) => {
    const at = order.indexOf(id);
    return at === -1 ? Number.MAX_SAFE_INTEGER : at;
  };
  const linked = (x: string, y: string) => edges.some((e) => (e.from === x && e.to === y) || (e.from === y && e.to === x));
  const out: Overlap[] = [];
  for (const o of overlaps) {
    const [x, y] = o.items;
    if (!set.has(x) || !set.has(y) || x === y || linked(x, y)) continue;
    const [a, b] = rank(x) <= rank(y) ? [x, y] : [y, x];
    if (out.some((p) => p.a === a && p.b === b)) continue;
    out.push({ a, b, paths: [...o.paths] });
  }
  return out;
}
