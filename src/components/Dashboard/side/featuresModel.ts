/**
 * The pure parts of all features (`AFT-all-features.md`): the groups, the
 * filters, and the search. It reads the model of the project line.
 */
import type { LineFeature, LineMilestone, ProjectLineModel } from "../line/projectLineModel";

export type FeatureFilter = "open" | "you" | "running" | "all";

export const FILTERS: readonly { value: FeatureFilter; label: string }[] = [
  { value: "open", label: "Open" },
  { value: "you", label: "Needs you" },
  { value: "running", label: "Running" },
  { value: "all", label: "All" },
];

export interface FeatureRow {
  feature: LineFeature;
  /** The milestone of the row, or null for a feature with no plan. */
  milestoneId: string | null;
}

export interface FeatureGroup {
  key: string;
  name: string;
  merged: number;
  total: number;
  due: string | null;
  /** AFT-FR-NQHM. */
  current: boolean;
  rows: FeatureRow[];
}

const isMerged = (f: LineFeature): boolean => f.tone === "merged";

/** AFT-FR-YJUE. */
export function inFilter(feature: LineFeature, filter: FeatureFilter): boolean {
  switch (filter) {
    case "open":
      return !isMerged(feature);
    case "you":
      return feature.marks.some((m) => m.kind === "you" || m.kind === "failed");
    case "running":
      return feature.marks.some((m) => m.kind === "agent");
    case "all":
      return true;
  }
}

const rowsOf = (m: LineMilestone): FeatureRow[] => m.features.map((feature) => ({ feature, milestoneId: m.id }));

/** AFT-FR-DDWS: the milestones from the current one, then the finished ones, then the features with no plan. */
export function featureGroups(model: ProjectLineModel): FeatureGroup[] {
  const groups: FeatureGroup[] = model.milestones.map((m, at) => ({
    key: m.id,
    name: m.name,
    merged: m.merged,
    total: m.total,
    due: m.due,
    // Where no milestone is the current one, the first one stands open.
    current: m.current || (at === 0 && !model.milestones.some((other) => other.current)),
    rows: rowsOf(m),
  }));
  if (model.done.length > 0) {
    groups.push({
      key: "finished",
      name: "Finished milestones",
      merged: model.done.reduce((n, m) => n + m.merged, 0),
      total: model.done.reduce((n, m) => n + m.total, 0),
      due: null,
      current: false,
      rows: model.done.flatMap(rowsOf),
    });
  }
  if (model.loose.length > 0) {
    groups.push({
      key: "unplanned",
      name: "Not planned",
      merged: 0,
      total: model.loose.length,
      due: null,
      current: model.milestones.length === 0 && model.done.length === 0,
      rows: model.loose.map((feature) => ({ feature, milestoneId: null })),
    });
  }
  return groups;
}

export interface ShownGroup extends FeatureGroup {
  /** The rows of the filter, or of the search. */
  shown: FeatureRow[];
  /** AFT-FR-EOSI: the merged rows that stand in one closed row. */
  folded: FeatureRow[];
}

/** AFT-FR-EOSI, AFT-FR-HMXZ: what each group shows. A group with nothing to show is left out. */
export function shownGroups(groups: readonly FeatureGroup[], filter: FeatureFilter, query: string): ShownGroup[] {
  const text = query.trim().toLowerCase();
  return groups.flatMap((group) => {
    if (text !== "") {
      const shown = group.rows.filter((r) => r.feature.name.toLowerCase().includes(text));
      return shown.length > 0 ? [{ ...group, shown, folded: [] }] : [];
    }
    const merged = filter === "all" ? [] : group.rows.filter((r) => isMerged(r.feature));
    const shown = group.rows.filter((r) => inFilter(r.feature, filter) && !merged.includes(r));
    // A finished group stays under Open, so that its rows are one click away.
    const stays = shown.length > 0 || (filter === "open" && merged.length > 0);
    return stays ? [{ ...group, shown, folded: merged }] : [];
  });
}
