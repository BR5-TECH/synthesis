/**
 * The delivery plan as the Factory region reads it: the names of the items and
 * where each one sits (`WQU-work-queue.md` WQU-FR-MKVU, `INB-decision-inbox.md`
 * INB-FR-SIYJ).
 *
 * The Factory state holds no item name (FOR-FR-KXZU), so the region reads the
 * plan of the delivery source once for the names and the containment. The plan
 * gives no order to the region: the order is the answer of `get_factory_state`
 * (FOR-FR-TXHL). The read writes nothing.
 */
import * as api from "../api";
import { parseFlowDocument, type FlowDocument, type FlowItem } from "./flowDocument";

/** One item of the plan, with the fields the Factory region reads. */
export interface PlanItem {
  id: string;
  kind: FlowItem["kind"];
  name: string;
  parentId: string | null;
  /** FDL-FR-GYWL: the release of a milestone or of a defect, or null. */
  release: string | null;
  /** The plan priority, `normal` where absent. */
  priority: "high" | "normal" | "low";
  /** FLO-FR-ZEJU: the paths that a task or a defect changes (CRA-FR-WIVJ, BTD-FR-LYVK). */
  footprint?: string[];
}

/** FLO-FR-15: one edge of the plan. `blocks` runs from the blocking item to the blocked one. */
export interface PlanEdge {
  from: string;
  to: string;
  type: "blocks" | "relates";
}

/** The plan of the delivery source, indexed by item id. */
export interface FactoryPlan {
  items: PlanItem[];
  byId: Map<string, PlanItem>;
  /** The edges of the plan (CRA-FR-VPAG). Absent where a caller built a plan with none. */
  edges?: PlanEdge[];
}

/** The optional fields of a plan item that the delivery plan adds (FGV). */
type ExtendedFlowItem = FlowItem & { release?: unknown; priority?: unknown };

function toPlanItem(item: ExtendedFlowItem): PlanItem {
  const priority = item.priority === "high" || item.priority === "low" ? item.priority : "normal";
  return {
    id: item.id,
    kind: item.kind,
    name: item.name,
    parentId: item.parentId ?? null,
    release: typeof item.release === "string" && item.release !== "" ? item.release : null,
    priority,
    ...(item.footprint && item.footprint.length > 0 ? { footprint: [...item.footprint] } : {}),
  };
}

/**
 * The plan of `doc`, indexed. `raw` is the document as JSON, so a field that
 * the parser of this build does not keep (`release`, `priority`) is still read.
 */
export function planOf(doc: FlowDocument, raw?: unknown): FactoryPlan {
  const rawItems = new Map<string, Record<string, unknown>>();
  const list = (raw as { items?: unknown } | undefined)?.items;
  if (Array.isArray(list)) {
    for (const entry of list) {
      if (entry && typeof entry === "object" && typeof (entry as { id?: unknown }).id === "string") {
        rawItems.set((entry as { id: string }).id, entry as Record<string, unknown>);
      }
    }
  }
  const items = doc.items.map((item) => {
    const extra = rawItems.get(item.id) ?? {};
    return toPlanItem({ ...extra, ...item } as ExtendedFlowItem);
  });
  const edges = (doc.edges ?? []).map((e) => ({ from: e.from, to: e.to, type: e.type }));
  return { items, byId: new Map(items.map((item) => [item.id, item])), edges };
}

/** The nearest milestone ancestor of `itemId`, or null. */
export function milestoneOf(plan: FactoryPlan, itemId: string): string | null {
  let current = plan.byId.get(itemId);
  const seen = new Set<string>();
  while (current && !seen.has(current.id)) {
    seen.add(current.id);
    if (current.kind === "milestone") return current.id;
    current = current.parentId ? plan.byId.get(current.parentId) : undefined;
  }
  return null;
}

/** The nearest feature ancestor of `itemId`, the item itself excluded, or null. */
export function featureOf(plan: FactoryPlan, itemId: string): string | null {
  const start = plan.byId.get(itemId);
  let current = start?.parentId ? plan.byId.get(start.parentId) : undefined;
  const seen = new Set<string>();
  while (current && !seen.has(current.id)) {
    seen.add(current.id);
    if (current.kind === "feature") return current.id;
    current = current.parentId ? plan.byId.get(current.parentId) : undefined;
  }
  return null;
}

/**
 * Read the plan of the delivery source: the Flow file of a `file` source, or
 * the cached GitHub plan of a `github` source. Null where the source is `none`.
 */
export async function loadFactoryPlan(): Promise<FactoryPlan | null> {
  const source = await api.getDeliverySource();
  if (source.kind === "none") return null;
  let body: string;
  if (source.kind === "file") {
    body = (await api.loadArtifactContentsById(source.flowId)).body;
  } else {
    body = JSON.stringify((await api.loadGithubDeliveryPlan(false)).document ?? {});
  }
  if (body.trim() === "") return planOf({ version: 3, name: "", references: [], items: [], edges: [] });
  const parsed = parseFlowDocument(body);
  if (!parsed.ok) throw new Error(parsed.error);
  return planOf(parsed.doc, JSON.parse(body) as unknown);
}
