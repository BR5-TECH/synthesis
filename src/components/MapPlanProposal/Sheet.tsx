/**
 * MPV-FR-CTTA .. MPV-FR-IZLJ: the review sheet over the Delivery canvas: a
 * header, the list of rows, the detail of the selected row, and the review
 * bar. Its host is the positioned box of the canvas area, so the Discussion
 * column and its composer stay usable while it shows.
 */
import { isImeComposing } from "../../imeComposition";
import { useEffect, useRef, useSyncExternalStore, type KeyboardEvent } from "react";

import { hasNoChange, isEditable } from "../../state/mapPlan/edits";

import type { MapPlanProposal } from "../../types";
import {
  isRetryable,
  rowId,
  rowStatuses,
  rowTitle,
  summaryOf,
  type RowStatus,
} from "../../state/mapPlan/derive";
import { openPackageGo, packageIsOpen, packageOfRow } from "../../state/mapPlan/packages";
import type { MapPlanReviewStore } from "../../state/mapPlan/reviewStore";
import { Icon } from "../icons";
import { Detail } from "./Detail";
import type { MapPlanHost } from "./host";
import { OpBadge, RowKind, RowRef, StatusDot } from "./parts";
import { issueCount, retryFailedLabel } from "./words";

/** MPV-FR-ENVX / MPV-FR-XAOG: the list of rows. An entry takes Enter or Space. */
function NavList({
  proposal,
  statuses,
  selectedKey,
  host,
  onSelect,
}: {
  proposal: MapPlanProposal;
  statuses: readonly RowStatus[];
  selectedKey: string | null;
  host: MapPlanHost | null;
  onSelect: (key: string) => void;
}) {
  const keyDown = (e: KeyboardEvent<HTMLDivElement>, at: number) => {
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      onSelect(proposal.rows[at].key);
      return;
    }
    // The list is a listbox, so the arrow keys move between its options.
    const step = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
    const next = at + step;
    if (step === 0 || next < 0 || next >= proposal.rows.length) return;
    e.preventDefault();
    onSelect(proposal.rows[next].key);
    (e.currentTarget.parentElement?.children[next] as HTMLElement | undefined)?.focus();
  };
  return (
    <div className="pp-list" role="listbox" aria-label="Proposed changes">
      {proposal.rows.map((row, i) => (
        <div
          key={row.key}
          className="pp-nav"
          role="option"
          tabIndex={0}
          aria-selected={row.key === selectedKey}
          data-sel={row.key === selectedKey}
          data-testid="pp-nav"
          onClick={() => onSelect(row.key)}
          onKeyDown={(e) => keyDown(e, i)}
        >
          <div className="pp-nav__top">
            <OpBadge row={row} />
            <RowKind row={row} host={host} />
            <RowRef row={row} />
            <StatusDot status={statuses[i]} />
          </div>
          <div className="pp-nav__title">{rowTitle(row)}</div>
        </div>
      ))}
    </div>
  );
}

/** MPV-FR-MTSP .. MPV-FR-IZLJ: the review bar. */
function ReviewBar({
  proposal,
  statuses,
  selectedKey,
  onSelect,
  onGo,
  onAll,
  onRetryFailed,
}: {
  proposal: MapPlanProposal;
  statuses: readonly RowStatus[];
  selectedKey: string | null;
  onSelect: (key: string) => void;
  /** MPV-FR-DSCA: open the Go window on the package of the selected row, or null. */
  onGo: (() => void) | null;
  onAll: (action: "accept" | "reject") => void;
  onRetryFailed: () => void;
}) {
  const n = proposal.rows.length;
  const at = Math.max(0, proposal.rows.findIndex((r) => r.key === selectedKey));
  const busy = statuses.includes("applying");
  // MPV-FR-BCWB: every row that failed for a temporary cause can go again.
  const retryable = proposal.rows.filter((r, i) => statuses[i] === "failed" && isRetryable(r)).length;
  const retryAll =
    retryable > 0 ? (
      <button type="button" className="btn btn--default btn--sm" disabled={busy} onClick={onRetryFailed}>
        {retryFailedLabel(retryable)}
      </button>
    ) : null;
  if (!statuses.includes("pending") && !busy) {
    const count = (s: RowStatus) => statuses.filter((x) => x === s).length;
    const failed = count("failed");
    return (
      <div className="pp-bar pp-bar--done" data-testid="pp-bar">
        <span>
          All rows decided: <b>{count("applied")}</b> applied, <b>{count("rejected")}</b> rejected
          {failed > 0 && (
            <>
              , <b>{failed}</b> failed
            </>
          )}
        </span>
        {retryAll && <span className="pp-bar__spacer" />}
        {retryAll}
      </div>
    );
  }
  return (
    <div className="pp-bar" data-testid="pp-bar">
      <span>
        reviewing change <b>{at + 1}</b> of {n}
      </span>
      <button
        type="button"
        className="btn btn--ghost btn--sm"
        disabled={at <= 0}
        onClick={() => onSelect(proposal.rows[at - 1].key)}
      >
        Previous
      </button>
      <button
        type="button"
        className="btn btn--ghost btn--sm"
        disabled={at >= n - 1}
        onClick={() => onSelect(proposal.rows[at + 1].key)}
      >
        Next
      </button>
      <span className="pp-bar__spacer" />
      {retryAll}
      <button type="button" className="btn btn--ghost btn--sm" disabled={busy} onClick={() => onAll("reject")}>
        Reject all
      </button>
      {/* MPV-FR-DSCA: the package of the selected row goes in one step. */}
      <button type="button" className={onGo ? "btn btn--sm" : "btn btn--primary btn--sm"} disabled={busy} onClick={() => onAll("accept")}>
        Accept all
      </button>
      {onGo && (
        <button type="button" className="btn btn--primary btn--sm" disabled={busy} onClick={onGo} data-testid="pp-go">
          Go…
        </button>
      )}
    </div>
  );
}

export function ReviewSheet({
  store,
  host,
  placement = "map",
}: {
  store: MapPlanReviewStore;
  host: MapPlanHost | null;
  /** MPV-FR-ZQRE: "tab" for the sheet over the content of a tab other than the Map tab. */
  placement?: "map" | "tab";
}) {
  useSyncExternalStore(store.subscribe, store.getVersion);
  const snap = store.snapshot();
  const review = snap.review;
  const sheet = useRef<HTMLDivElement>(null);
  // MPV-FR-EDDV: everything below reads the proposal as it would be after the
  // draft edits. The held proposal keeps the values of the agent.
  const held = review ? store.proposalOf(review.discussionId, review.proposalId) : null;
  const proposal = held ? store.viewOf(held) : null;

  // MPV-FR-PBAD: the sheet takes the focus when it opens. MPV-FR-KHDP: a sheet
  // that opened on its own leaves the focus where it was.
  const openedFor = review?.proposalId ?? null;
  const openedAuto = review?.auto === true;
  useEffect(() => {
    if (openedFor !== null && !openedAuto) sheet.current?.focus({ preventScroll: true });
    // The focus is taken once, when the sheet opens for a proposal.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [openedFor]);

  // MPV-FR-XAOG: a decision removes the control that had the focus. Where the
  // focus fell to the page, it goes back to the sheet, so Escape still closes
  // it. A focus the author moved elsewhere stays where it is.
  const refocus = useRef(false);
  useEffect(() => {
    if (!refocus.current) return;
    const active = document.activeElement;
    const el = sheet.current;
    // A sheet that closed keeps no request: the next sheet starts without one.
    if (!el) {
      refocus.current = false;
      return;
    }
    if (el.contains(active)) return;
    if (active === null || active === document.body) el.focus({ preventScroll: true });
    else refocus.current = false;
  });

  if (!review || !proposal) return null;
  const statuses = rowStatuses(proposal, snap.busy);
  const at = proposal.rows.findIndex((r) => r.key === review.selectedKey);
  const index = at >= 0 ? at : 0;
  const row = proposal.rows[index];
  const agentRow = held?.rows[index] ?? row;
  const pack = packageOfRow(proposal, row.key);
  const { discussionId } = review;
  const keepFocus = () => {
    refocus.current = true;
  };
  const decide = (action: "accept" | "reject" | "reopen" | "retry") => {
    keepFocus();
    // MPV-FR-CAQL: only a decision the backend answered moves the selection.
    void store.decide(discussionId, proposal.id, row.key, action).then((answered) => {
      if (answered && action !== "reopen") {
        store.advanceFrom(row.key);
        // MPV-FR-BBQY: the last decision closes the sheet.
        store.closeWhenDecided(discussionId, proposal.id, [row.key]);
      }
      keepFocus();
    });
  };
  const reprepareId = rowId(proposal.id, "");

  return (
    <div
      ref={sheet}
      className="pp-sheet"
      data-placement={placement}
      role="dialog"
      aria-modal="false"
      aria-label="Plan proposal review"
      tabIndex={-1}
      data-testid="pp-sheet"
      onKeyDown={(e) => {
        if (e.key === "Escape" && !isImeComposing(e)) {
          e.stopPropagation();
          store.closeReview(true);
        }
      }}
    >
      <div className="pp-sheet__head">
        <span className="pp-sheet__icon" aria-hidden="true">
          <Icon.Layers size={14} />
        </span>
        <span className="pp-sheet__title">Plan proposal</span>
        <span className="pp-sheet__meta">{issueCount(proposal)}</span>
        <span className="pp-sheet__sum">{summaryOf(proposal)}</span>
        <button
          type="button"
          className="btn btn--ghost btn--icon btn--sm"
          aria-label="Close review"
          onClick={() => store.closeReview(true)}
        >
          <Icon.X size={14} />
        </button>
      </div>
      <div className="pp-sheet__body">
        <NavList
          proposal={proposal}
          statuses={statuses}
          selectedKey={row.key}
          host={host}
          onSelect={store.select}
        />
        <Detail
          key={row.key}
          proposal={proposal}
          row={row}
          status={statuses[index]}
          refusal={snap.refusals.get(rowId(proposal.id, row.key)) ?? null}
          reprepareRefusal={snap.refusals.get(reprepareId) ?? null}
          reprepareBusy={snap.busy.has(reprepareId)}
          proposer={snap.proposers.get(proposal.id) ?? null}
          host={host}
          noChange={hasNoChange(row)}
          discard={snap.discarded.get(rowId(proposal.id, row.key)) ?? null}
          edit={{
            store,
            discussionId,
            proposalId: proposal.id,
            proposal,
            agentRow,
            editable: isEditable(agentRow, statuses[index] === "applying"),
            edited: held ? store.editedFields(held, row.key) : [],
            catalog: snap.catalog,
            base: store.baseOf(proposal.id, row.key),
            draft: store.draftOf(proposal.id, row.key),
          }}
          actions={{
            accept: () => decide("accept"),
            reject: () => decide("reject"),
            reopen: () => decide("reopen"),
            revertRow: () => store.revertRow(discussionId, proposal.id, row.key),
            retry: () => decide("retry"),
            reprepare: () => void store.requestReprepare(discussionId, proposal.id),
            discuss: () => host?.discuss(row.kind === "modify_issue" ? row.fields.number : null),
          }}
        />
      </div>
      <ReviewBar
        proposal={proposal}
        statuses={statuses}
        selectedKey={row.key}
        onSelect={store.select}
        onGo={pack && packageIsOpen(proposal, pack) ? () => openPackageGo(store, discussionId, proposal.id, pack.key) : null}
        onAll={(action) => {
          void store.decideAll(discussionId, proposal.id, action).then((sent) => {
            store.advanceFrom(row.key);
            // MPV-FR-VXHC: a run that leaves no row pending closes the sheet.
            store.closeWhenDecided(discussionId, proposal.id, sent);
            keepFocus();
          });
        }}
        onRetryFailed={() => {
          // MPV-FR-XAOG: the run removes the control that has the focus, so the
          // sheet takes it back.
          keepFocus();
          void store.retryFailed(discussionId, proposal.id).then(() => keepFocus());
        }}
      />
    </div>
  );
}
