/**
 * The groups and rows of the Gaps view (`HLE-hld-editor.md` HLE-FR-QMTB,
 * HLE-FR-ZNFJ), from the gap analysis of the whole project.
 */
import type { HldCheckFinding, HldGaps, HldIndex, ShelfEntry } from "../../../types";
import { findPart } from "./hldModel";

export interface GapRow {
  key: string;
  /** The name that the row shows. */
  name: string;
  /** The part that activating the row opens, or null where the name matches none. */
  target: { path: string; key: string; requirementId: string | null; title: string } | null;
  /** The muted lines under the name. */
  details: string[];
  /** What the row offers. */
  offers: "no_ticket" | "remove_decision" | "take_off_shelf" | null;
}

export interface GapGroup {
  title: string;
  rows: GapRow[];
}

/** HLE-FR-QMTB, RMP-FR-WVPE: what the Gaps view and the roadmap say with no gap and no check. */
export const NO_CHECK_NOTE = "No check ran yet. Text with no requirement ID needs a check to show its gaps.";

/** The group of the parts that have no gap by a choice of the author. It is not counted. */
export const DECIDED_GROUP = "Decided";

const KIND_WORDS: Record<HldCheckFinding["kind"], string> = {
  no_ticket: "No ticket",
  partial: "Partial",
  disagrees: "Disagrees",
};

/** Each part that needs no ticket or is on the shelf, so the author can take the choice back. */
function decidedRows(gaps: HldGaps, index: HldIndex, shelf: readonly ShelfEntry[]) {
  const noTicket = gaps.decisions.filter((d) => d.decision === "no_ticket").map((d) => d.part);
  const shelved = shelf.flatMap((e) => (e.target.kind === "hld_feature" ? [e.target.featureId] : []));
  return [...new Set([...noTicket, ...shelved])]
    .filter((name) => findPart(index, name))
    .map((name) => ({
      name,
      words: [...(noTicket.includes(name) ? ["No ticket needed"] : []), ...(shelved.includes(name) ? ["On the shelf"] : [])],
      offers: noTicket.includes(name) ? ("remove_decision" as const) : ("take_off_shelf" as const),
    }));
}

export function gapGroups(
  gaps: HldGaps | null,
  index: HldIndex,
  itemName: (itemId: string) => string,
  shelf: readonly ShelfEntry[] = [],
): GapGroup[] {
  if (!gaps) return [];
  const row = (name: string, more: Partial<GapRow> = {}): GapRow => {
    const found = findPart(index, name);
    return {
      key: name,
      name,
      target: found
        ? { path: found.file.path, key: found.part.key, requirementId: found.part.requirementId, title: found.part.title }
        : null,
      details: [],
      offers: null,
      ...more,
    };
  };
  const items = (ids: readonly string[]) => ids.map(itemName);

  const cited = new Map(gaps.unknownCitations.map((c) => [c.featureId, c.itemIds]));
  const unmatched = [...new Set([...cited.keys(), ...gaps.missingDecisions])].filter((name) => !findPart(index, name));
  const duplicated = [...new Set(index.duplicates.map((d) => d.id))];

  // A part that the last check reported stands with the text of its finding alone.
  const reported = new Set(gaps.findings.filter((f) => f.kind === "no_ticket").map((f) => f.part));

  const groups: GapGroup[] = [
    {
      title: "No ticket",
      rows: gaps.unplanned.filter((name) => !reported.has(name)).map((name) => row(name, { offers: "no_ticket" })),
    },
    {
      title: "Changed",
      rows: gaps.changedSincePlanned.map((c) => row(c.featureId, { details: items(c.itemIds) })),
    },
    {
      title: "Not in the HLD",
      rows: unmatched.map((name) =>
        row(name, {
          details: items(cited.get(name) ?? []),
          offers: gaps.missingDecisions.includes(name) ? "remove_decision" : null,
        }),
      ),
    },
    {
      title: "From the last check",
      rows: gaps.findings.map((f, i) =>
        row(f.part, {
          key: `${i}:${f.part}`,
          details: [`${KIND_WORDS[f.kind]}: ${f.text}`, ...(f.ticket ? [itemName(f.ticket)] : [])],
          offers: f.kind === "no_ticket" && findPart(index, f.part) ? "no_ticket" : null,
        }),
      ),
    },
    { title: "Sections changed since the check", rows: gaps.changedSections.map((name) => row(name)) },
    {
      title: "Duplicate IDs",
      rows: duplicated.map((id) => {
        const first = findPart(index, id);
        const places = [
          ...(first ? [`${first.file.path}:${first.part.line}`] : []),
          ...index.duplicates.filter((d) => d.id === id).map((d) => `${d.path}:${d.line}`),
        ];
        return row(id, { details: places });
      }),
    },
    {
      title: DECIDED_GROUP,
      rows: decidedRows(gaps, index, shelf).map(({ name, words, offers }) => row(name, { details: words, offers })),
    },
  ];
  return groups.filter((g) => g.rows.length > 0);
}

/** HLE-FR-ESMW: the count of the rows of the Gaps view that are a gap or a fault. */
export function gapCount(groups: readonly GapGroup[]): number {
  return groups.filter((g) => g.title !== DECIDED_GROUP).reduce((sum, g) => sum + g.rows.length, 0);
}
