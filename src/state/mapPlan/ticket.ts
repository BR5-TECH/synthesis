/**
 * A row that takes an existing ticket into the plan (`MPR-map-plan-proposals.md`
 * MPR-FR-XTPU): what it changes in the ticket, and whether the author keeps the ticket as
 * it is (`DPR-dashboard-proposal-review.md` DPR-FR-AWMC, DPR-FR-YFJU). Pure functions.
 */
import type { MapPlanProposal, MapPlanRow, RowChange, TicketRef } from "../../types";

/** The ticket that a row takes, or null. */
export const ticketOf = (row: MapPlanRow): TicketRef | null => (row.kind === "create_issue" ? (row.fields.ticket ?? null) : null);

/** Line endings and the space at the end say nothing about a text. The accept has the same rule. */
export const sameText = (a: string, b: string): boolean => {
  const plain = (t: string) => t.replace(/\r\n/g, "\n").trimEnd();
  return plain(a) === plain(b);
};

/** MPV-FR-XUMS: each field of the ticket that the row changes, as a change of a plan issue shows it. */
export function ticketChanges(row: MapPlanRow): RowChange[] {
  if (row.kind !== "create_issue" || !row.fields.ticket) return [];
  const { fields } = row;
  const { ticket } = row.fields;
  const parent = fields.parent ?? null;
  const old = ticket.parent === null ? null : { issue: ticket.parent };
  const milestone = fields.milestoneRow ? { row: fields.milestoneRow } : (fields.milestone ?? null);
  const added = fields.labels.filter((name) => !ticket.labels.some((l) => l.toLowerCase() === name.toLowerCase()));
  const hld = fields.hld ?? [];
  const change = (field: RowChange["field"], before: unknown, after: unknown, more: Partial<RowChange> = {}): RowChange => ({ field, before, after, ...more });
  const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);
  return [
    fields.title !== ticket.title ? change("title", ticket.title, fields.title) : null,
    (fields.type ?? null) !== ticket.type ? change("type", ticket.type, fields.type ?? null) : null,
    milestone && "row" in milestone ? change("milestone", ticket.milestone, milestone) : milestone?.number !== ticket.milestone?.number ? change("milestone", ticket.milestone, milestone) : null,
    same(parent, old) ? null : change("parent", old, parent),
    added.length > 0 ? change("labels", ticket.labels, [...ticket.labels, ...added], { added, removed: [] }) : null,
    fields.release ? change("release", null, fields.release) : null,
    fields.priority ? change("priority", null, fields.priority) : null,
    same(hld, ticket.hld) ? null : change("hld", ticket.hld, hld),
    sameText(fields.body ?? "", ticket.body) ? null : change("body", ticket.body, fields.body ?? ""),
  ].filter((c): c is RowChange => c !== null);
}

/** What changes in the ticket on GitHub, in the words of the line. The HLD features are a line of its text. */
const WORDS: Partial<Record<RowChange["field"], string>> = {
  title: "the title",
  body: "the text",
  type: "the Type",
  milestone: "the milestone",
  parent: "the parent",
  labels: "the labels",
  release: "the release",
  priority: "the priority",
  hld: "the HLD line",
};

export interface TicketLine {
  /** What changes on GitHub: `the title and the text`. Null where the author keeps it, or nothing changes. */
  changes: string | null;
  /** The agent changes the title or the text, so the author can keep them. */
  canKeep: boolean;
}

/** DPR-FR-AWMC, DPR-FR-YFJU: the line about the ticket on GitHub, or null where the row changes none of it. A Flow plan changes no ticket. */
export function ticketLine(proposal: MapPlanProposal, row: MapPlanRow, agentRow: MapPlanRow): TicketLine | null {
  if (proposal.source === "file" || !ticketOf(row)) return null;
  const now = ticketChanges(row).flatMap((c) => WORDS[c.field] ?? []);
  const canKeep = ticketChanges(agentRow).some((c) => c.field === "title" || c.field === "body");
  if (now.length === 0 && !canKeep) return null;
  const changes = now.length < 2 ? (now[0] ?? null) : `${now.slice(0, -1).join(", ")} and ${now[now.length - 1]}`;
  return { changes, canKeep };
}
