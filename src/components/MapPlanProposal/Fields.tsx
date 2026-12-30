/**
 * MPV-FR-CCDM .. MPV-FR-OCYF: the field changes of a row: an uppercase label
 * column and the value before struck through, an arrow, and the value after.
 */
import { useContext, type ReactNode } from "react";

import type { MapPlanProposal, MapPlanRow, OrderRef, RowChange, TrackerFacts } from "../../types";
import { rowTitle } from "../../state/mapPlan/derive";
import { ticketChanges, ticketOf } from "../../state/mapPlan/ticket";
import { boardDot, BoardStatusNamesContext } from "../Flow/boardStatus";
import { Icon } from "../icons";
import { closedWord, TASK_FIELD_ORDER, FIELD_ORDER, MILESTONE_FIELD_ORDER, milestoneCounts, plainValue } from "./words";

type Tone = "old" | "new";

export function Value({ tone, mono, children }: { tone: Tone; mono?: boolean; children: ReactNode }) {
  return <span className={`pp-v${mono ? " pp-v--mono" : ""} pp-v--${tone}`}>{children}</span>;
}

/** MPV-FR-JBNC: a Status value with the status dot of the board. */
function StatusValue({ tone, name }: { tone: Tone; name: string }) {
  const names = useContext(BoardStatusNamesContext);
  const tracker: TrackerFacts = {
    itemId: "",
    ref: { kind: "issue", number: 0, url: "" },
    state: "open",
    closeReason: null,
    updatedAt: "",
    status: name,
    claimEligible: false,
    externalBlockers: [],
  };
  const dot = boardDot({ tracker }, names);
  return (
    <Value tone={tone}>
      <i className="dm-dot" data-s={dot ?? "backlog"} aria-hidden="true" />
      {name}
    </Value>
  );
}

function Arrow() {
  return (
    <span className="pp-arrow" aria-label="to">
      <Icon.ArrowRight size={12} aria-hidden="true" />
    </span>
  );
}

function present(value: unknown): boolean {
  return value !== null && value !== undefined && value !== "";
}

/** MPV-FR-CGOG: the title of the row of the same proposal that a parent value
 * names, or `null` where the value names a plan issue. */
function parentRowTitle(proposal: MapPlanProposal, value: unknown): string | null {
  if (typeof value !== "object" || value === null || !("row" in value)) return null;
  const key = (value as { row: unknown }).row;
  const named = proposal.rows.find((r) => r.key === key);
  return named ? rowTitle(named) : "a new issue";
}

/** MPV-FR-LQLS / MPV-FR-HSIW: the names of what must merge first, or `none`. */
function orderNames(proposal: MapPlanProposal, value: unknown): string {
  const refs = Array.isArray(value) ? (value as OrderRef[]) : [];
  const names = refs.map((ref) => {
    if (!("row" in ref)) return ref.name;
    const named = proposal.rows.find((r) => r.key === ref.row);
    return named ? rowTitle(named) : "a new task";
  });
  return names.length > 0 ? names.join(", ") : "none";
}

/** One side of a field change, or nothing where the side is empty. */
function side(proposal: MapPlanProposal, change: RowChange, tone: Tone): ReactNode {
  const value = tone === "old" ? change.before : change.after;
  switch (change.field) {
    case "status":
      return present(value) ? <StatusValue tone={tone} name={plainValue(value)} /> : null;
    case "parent": {
      const title = parentRowTitle(proposal, value);
      return (
        <Value tone={tone} mono={title === null}>
          {title ?? plainValue(value)}
        </Value>
      );
    }
    case "milestone": {
      // MPV-FR-MSWT: a milestone row of the same proposal gives its title.
      const title = parentRowTitle(proposal, value);
      return (
        <Value tone={tone} mono>
          {title === null ? plainValue(value) : title === "a new issue" ? "a new milestone" : title}
        </Value>
      );
    }
    case "after":
      return <Value tone={tone}>{orderNames(proposal, value)}</Value>;
    case "due":
      return (
        <Value tone={tone} mono>
          {plainValue(value)}
        </Value>
      );
    default:
      return <Value tone={tone}>{plainValue(value)}</Value>;
  }
}

/** MPV-FR-CCDM / MPV-FR-JBNC / MPV-FR-LYKS: the value cell of one change. */
export function ChangeValue({ proposal, change }: { proposal: MapPlanProposal; change: RowChange }) {
  if (change.field === "title" || change.field === "name" || change.field === "description") {
    return (
      <div className="pp-fields__v pp-fields__v--stack">
        <span className="pp-text-old">{plainValue(change.before)}</span>
        <span className="pp-text-new">{plainValue(change.after)}</span>
      </div>
    );
  }
  if (change.field === "labels") {
    return (
      <div className="pp-fields__v">
        {(change.added ?? []).map((name) => (
          <Value key={`+${name}`} tone="new">
            + {name}
          </Value>
        ))}
        {(change.removed ?? []).map((name) => (
          <Value key={`-${name}`} tone="old">
            <span className="pp-sr-only">removed </span>
            {name}
          </Value>
        ))}
      </div>
    );
  }
  if (change.field === "state") {
    return (
      <div className="pp-fields__v">
        <Value tone="old">{plainValue(change.before)}</Value>
        <Arrow />
        <Value tone="new">{plainValue(change.after)}</Value>
      </div>
    );
  }
  if (change.field === "close") {
    return (
      <div className="pp-fields__v">
        <Value tone="old">open</Value>
        <Arrow />
        <Value tone="new">{closedWord(change)}</Value>
      </div>
    );
  }
  return (
    <div className="pp-fields__v">
      {side(proposal, change, "old")}
      {present(change.before) && <Arrow />}
      {side(proposal, change, "new")}
    </div>
  );
}

/** MPV-FR-OCYF: the fields an added row sets, each as a value after alone. */
function createdFields(proposal: MapPlanProposal, row: MapPlanRow & { kind: "create_issue" }) {
  const f = row.fields;
  const out: { label: string; value: ReactNode }[] = [];
  const cell = (value: ReactNode) => <div className="pp-fields__v">{value}</div>;
  if (f.milestoneRow) {
    // MPV-FR-MSWT: the title of the milestone row that gives the milestone.
    const named = proposal.rows.find((r) => r.key === f.milestoneRow);
    out.push({
      label: "Milestone",
      value: cell(<Value tone="new" mono>{named ? rowTitle(named) : "a new milestone"}</Value>),
    });
  }
  if (f.milestone) out.push({ label: "Milestone", value: cell(<Value tone="new" mono>{f.milestone.title}</Value>) });
  if (f.type) out.push({ label: "Type", value: cell(<Value tone="new">{f.type}</Value>) });
  if (f.parent) {
    const parent =
      "issue" in f.parent
        ? `#${f.parent.issue}`
        : (() => {
            const named = proposal.rows.find((r) => r.key === (f.parent as { row: string }).row);
            return named ? rowTitle(named) : "a new issue";
          })();
    out.push({ label: "Parent", value: cell(<Value tone="new" mono>{parent}</Value>) });
  }
  if (f.labels.length > 0) {
    out.push({
      label: "Labels",
      value: cell(
        f.labels.map((name) => (
          <Value key={name} tone="new">
            + {name}
          </Value>
        )),
      ),
    });
  }
  return out;
}

/** MPV-FR-MSKC: the fields that a new milestone sets, each as a value after alone. */
function createdMilestoneFields(row: MapPlanRow & { kind: "create_milestone" }) {
  const out: { label: string; value: ReactNode }[] = [];
  const cell = (value: ReactNode) => <div className="pp-fields__v">{value}</div>;
  if (row.fields.description) {
    out.push({ label: "Description", value: cell(<Value tone="new">{row.fields.description}</Value>) });
  }
  if (row.fields.due) {
    out.push({ label: "Due", value: cell(<Value tone="new" mono>{row.fields.due}</Value>) });
  }
  return out;
}

const NO_FIELD: readonly RowChange["field"][] = [];

/** `without` names the fields of a changed issue that the surface shows in another place. */
export function Fields({ proposal, row, without = NO_FIELD }: { proposal: MapPlanProposal; row: MapPlanRow; without?: readonly RowChange["field"][] }) {
  let entries: { label: string; value: ReactNode }[] = [];
  if (row.kind === "create_milestone") {
    entries = createdMilestoneFields(row);
  } else if (row.kind === "modify_milestone") {
    entries = MILESTONE_FIELD_ORDER.flatMap(({ field, label }) => {
      const change = row.fields.changes.find((c) => c.field === field);
      return change ? [{ label, value: <ChangeValue proposal={proposal} change={change} /> }] : [];
    });
    // MPV-FR-MSCL: a state change shows the counts of the plan issues.
    if (row.fields.changes.some((c) => c.field === "state")) {
      entries.push({
        label: "Issues",
        value: (
          <div className="pp-fields__v" data-testid="pp-milestone-counts">
            {milestoneCounts(row.fields.closedIssues, row.fields.openIssues)}
          </div>
        ),
      });
    }
  } else if (row.kind === "modify_issue" || ticketOf(row)) {
    // MPV-FR-XUMS: a ticket shows what the row changes in it.
    const changes = row.kind === "modify_issue" ? row.fields.changes : ticketChanges(row);
    entries = FIELD_ORDER.filter(({ field }) => !without.includes(field)).flatMap(({ field, label }) => {
      const change = changes.find((c) => c.field === field);
      return change ? [{ label, value: <ChangeValue proposal={proposal} change={change} /> }] : [];
    });
  } else if (row.kind === "create_issue") {
    entries = createdFields(proposal, row);
  } else if (row.kind === "modify_draft") {
    entries = TASK_FIELD_ORDER.flatMap(({ field, label }) => {
      const change = row.fields.changes.find((c) => c.field === field);
      return change ? [{ label, value: <ChangeValue proposal={proposal} change={change} /> }] : [];
    });
  } else if (row.kind === "new_draft" && (row.fields.after?.length ?? 0) > 0) {
    const names = orderNames(proposal, row.fields.after);
    entries = [{ label: "After", value: <div className="pp-fields__v"><Value tone="new">{names}</Value></div> }];
  }
  if (entries.length === 0) return null;
  return (
    <div className="pp-fields" data-testid="pp-fields">
      {entries.map(({ label, value }) => (
        <FieldRow key={label} label={label}>
          {value}
        </FieldRow>
      ))}
    </div>
  );
}

function FieldRow({ label, children }: { label: string; children: ReactNode }) {
  return (
    <>
      <span className="pp-fields__k">{label}</span>
      {children}
    </>
  );
}
