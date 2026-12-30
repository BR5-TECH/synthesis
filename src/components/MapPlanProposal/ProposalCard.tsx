/**
 * MPV-FR-KHDK .. MPV-FR-YZIZ: a plan proposal that changes only the item that
 * the issue view shows, as one card in the discussion of that item. The author
 * decides it there; the review sheet stays one press away.
 */
import { createContext, useEffect, useRef, useState, type ReactNode } from "react";

import { formatRelative } from "../ProjectPicker";
import { isRetryable, notApprovedText, proposalStatus, rowId, rowStatuses, rowTitle, type RowStatus } from "../../state/mapPlan/derive";
import type { MapPlanProposal, MapPlanRow, ProposalUpdateCounts } from "../../types";
import { usePlanProperties } from "../Flow/properties/context";
import { readyNote } from "../Flow/properties/StatusControl";
import { BodyDiffView } from "./BodyDiff";
import { Fields } from "./Fields";
import { useMapPlan } from "./host";
import { errorText, FIELD_ORDER } from "./words";

/** The item that the issue view shows, for the discussion column in it. */
export interface OpenItem {
  itemId: string;
  /** The `update` of the newest reference to each proposal in the shown thread. */
  newest: ReadonlyMap<string, ProposalUpdateCounts | undefined>;
  /** Run before the review sheet takes the place of the issue view. */
  beforeReview: () => void;
}

export const OpenItemContext = createContext<OpenItem | null>(null);

const FIELD_NAMES: Readonly<Record<string, string>> = {
  body: "description",
  ...Object.fromEntries(FIELD_ORDER.map(({ field, label }) => [field, label === "HLD" ? label : label.toLowerCase()])),
};

/** MPV-FR-DXRP: what a row is, where the card stands for a whole proposal. */
const NAMED: Readonly<Record<MapPlanRow["kind"], string>> = {
  create_issue: "New plan item",
  modify_issue: "Change of a plan item",
  create_milestone: "New milestone",
  modify_milestone: "Change of a milestone",
  new_draft: "New task",
  modify_draft: "Change of a task",
  drop_draft: "Task to remove",
};

/** MPV-FR-JNFH: the fields of a failed row by outcome, in words. */
function failedFields(row: MapPlanRow): { applied: string[]; not: string[] } {
  if (row.kind !== "modify_issue") return { applied: [], not: [] };
  const done = row.progress?.fieldsDone ?? [];
  const names = (applied: boolean) =>
    row.fields.changes.filter((c) => done.includes(c.field) === applied).map((c) => FIELD_NAMES[c.field] ?? c.field);
  return { applied: names(true), not: names(false) };
}

/** The status that the proposal sets, or null. */
function statusOf(proposal: MapPlanProposal): string | null {
  for (const row of proposal.rows) {
    const change = row.kind === "modify_issue" ? row.fields.changes.find((c) => c.field === "status") : undefined;
    if (typeof change?.after === "string") return change.after;
  }
  return null;
}

export function ProposalCard({
  proposal,
  proposer,
  item,
}: {
  proposal: MapPlanProposal;
  proposer: string | undefined;
  /** The open item, or null on a surface with no review (MPV-FR-DXRP). */
  item: OpenItem | null;
}) {
  const { store, host } = useMapPlan();
  const snap = store.snapshot();
  // MPV-FR-EDDV: an edit of the sheet that is not sent yet is part of what Accept sends.
  const view = store.viewOf(proposal);
  const [deciding, setDeciding] = useState(false);
  const footer = useRef<HTMLDivElement>(null);
  const status: RowStatus = deciding ? "applying" : proposalStatus(rowStatuses(proposal, snap.busy));

  // MIV-FR-ZFFS: what Accept does where the proposal sets the Ready status.
  const plan = usePlanProperties();
  const read = plan?.readReadyEffect;
  const sets = statusOf(view);
  const waits = status === "pending";
  const itemId = item?.itemId ?? null;
  useEffect(() => {
    if (waits && sets !== null && itemId !== null) read?.(itemId);
  }, [waits, sets, read, itemId]);
  const effect = itemId === null ? undefined : plan?.readyEffect(itemId);
  const note = effect?.status === sets ? readyNote(effect) : undefined;

  const run = async (work: () => Promise<unknown>) => {
    if (deciding) return;
    // MPV-FR-ROZD: the control goes away with the decision, so the footer takes its focus.
    footer.current?.focus({ preventScroll: true });
    setDeciding(true);
    try {
      await work();
    } finally {
      setDeciding(false);
    }
  };
  const decide = (action: "accept" | "reject") =>
    void run(() => store.decideAll(proposal.discussionId, proposal.id, action, true));
  const failed = proposal.rows.filter((r) => r.state === "failed");
  const retry = () =>
    void run(async () => {
      for (const row of failed.filter(isRetryable)) {
        await store.decide(proposal.discussionId, proposal.id, row.key, "retry", true);
      }
    });
  const refusals = proposal.rows.flatMap((r) => snap.refusals.get(rowId(proposal.id, r.key)) ?? []);
  const notApproved = proposal.rows.flatMap((r) => notApprovedText(r) ?? []);

  return (
    <section className="dds-question pp-card" aria-label="Proposed changes" data-testid="proposal-card" data-status={status}>
      <header className="dds-question__head">
        <span className="badge badge--ok">{item ? "change" : "proposal"}</span>
        {proposer && <span className="dds-question__author">{proposer}</span>}
        <span className="dds-stream__time">{formatRelative(proposal.createdAt)}</span>
      </header>
      <div className="pp-card__body">
        {view.rows.map((row) => (
          <div key={row.key} className="pp-card__row">
            {item === null && (
              <p className="pp-card__name">
                {NAMED[row.kind]}: <b>{rowTitle(row)}</b>
              </p>
            )}
            <Fields proposal={view} row={row} />
            <BodyDiffView row={row} />
          </div>
        ))}
      </div>
      <div ref={footer} className="dds-question__footer pp-card__foot" tabIndex={-1}>
        <div className="pp-card__out" role="status">
          {status === "applying" && ((proposal.source ?? "github") === "github" ? "Saving to GitHub…" : "Saving…")}
          {status === "applied" && <Outcome status="applied">Accepted</Outcome>}
          {status === "rejected" && <Outcome status="rejected">Rejected</Outcome>}
          {status === "failed" &&
            failed.map((row) => {
              const { applied, not } = failedFields(row);
              return (
                <Outcome key={row.key} status="failed">
                  {not.length > 0 ? `Not applied: ${not.join(", ")}. ` : ""}
                  {applied.length > 0 ? errorText(row).replace(" Nothing was sent.", "") : errorText(row)}
                  {applied.map((name) => (
                    <span key={name} className="pp-card__line">
                      {name} applied
                    </span>
                  ))}
                </Outcome>
              );
            })}
          {!deciding && [...refusals, ...notApproved].map((text, i) => (
            <span key={i} className="pp-card__line">
              {text}
            </span>
          ))}
        </div>
        {status === "pending" && (
          <>
            <button type="button" className="btn btn--primary btn--sm" onClick={() => decide("accept")}>
              Accept
            </button>
            <button type="button" className="btn btn--default btn--sm" onClick={() => decide("reject")}>
              Reject
            </button>
            {note && <span className="pp-card__note">Accept {note}</span>}
          </>
        )}
        {status === "failed" && failed.some(isRetryable) && (
          <button type="button" className="btn btn--default btn--sm" onClick={retry}>
            Retry
          </button>
        )}
        {host && status !== "applying" && (
          <button
            type="button"
            className="btn btn--ghost btn--sm pp-card__review"
            onClick={() => {
              item?.beforeReview();
              host.showDelivery();
              store.openReview(proposal.discussionId, proposal.id);
            }}
          >
            Review
          </button>
        )}
      </div>
    </section>
  );
}

function Outcome({ status, children }: { status: RowStatus; children: ReactNode }) {
  return (
    <span className="pp-card__outcome" data-s={status}>
      <i aria-hidden="true" />
      <span>{children}</span>
    </span>
  );
}
