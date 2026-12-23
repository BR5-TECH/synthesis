/**
 * MPV-FR-PIQU .. MPV-FR-JHCG: the footer of the detail, by the status of the
 * row: the decisions, the outcome, or the failure and the re-prepare request.
 */
import { useId } from "react";

import * as api from "../../api";
import { logWarn } from "../../logging";
import type { MapPlanProposal, MapPlanRow } from "../../types";
import type { RowStatus } from "../../state/mapPlan/derive";
import { Icon } from "../icons";
import { useMapPlan, type MapPlanHost } from "./host";
import { EditedMark } from "./editContext";
import { StatusWord } from "./parts";
import { blockWord, closedWord, errorText, milestoneStateWord, orphanSentence } from "./words";
import { openFeatureChangeRequests } from "../../state/factoryTabs";
import { featureOfRow, isDraftRow, isRetryable, notApprovedText, rowTitle } from "../../state/mapPlan/derive";
import { unpublishedRowId } from "../Factory/tabs/craModel";

export interface FooterActions {
  accept: () => void;
  reject: () => void;
  reopen: () => void;
  /** MPV-FR-EDMK: bring back the values of the agent for the whole row. */
  revertRow: () => void;
  /** MPV-FR-NOZO: apply the failed row again, with no agent. */
  retry: () => void;
  reprepare: () => void;
  discuss: () => void;
}

function openLink(url: string) {
  api.openTrackerLink(url).catch(() => {
    logWarn(["frontend", "remote"], "tracker link did not open", {});
  });
}

/** MPV-FR-PIQU / MPV-FR-BRYT: what an applied draft row did. */
const DRAFT_DONE = {
  new_draft: "Created the change",
  modify_draft: "Updated the change",
  drop_draft: "Archived the change",
} as const;

/** MPV-FR-PIQU: the outcome of an applied row. */
function Applied({ row, host }: { row: MapPlanRow; host: MapPlanHost | null }) {
  const { store } = useMapPlan();
  // MPV-FR-NCHG: a changed issue that applied no change sent nothing to GitHub.
  if (row.kind === "modify_issue" && Array.isArray(row.result?.appliedChanges) && row.result.appliedChanges.length === 0) {
    return (
      <div className="pp-out" data-testid="pp-no-change-applied">
        <span>No change applied</span>
        {(row.result?.editedFields?.length ?? 0) > 0 && <EditedMark field="row" />}
      </div>
    );
  }
  const edited = (row.result?.editedFields?.length ?? 0) > 0;
  if (isDraftRow(row)) {
    const draftId = row.kind === "drop_draft" ? undefined : row.result?.draftId;
    const featureId = featureOfRow(row);
    return (
      <div className="pp-out">
        <span>{DRAFT_DONE[row.kind]}</span>
        {edited && <EditedMark field="row" />}
        {draftId && host?.openDraft && (
          <button type="button" className="btn btn--ghost btn--sm" onClick={() => host.openDraft?.(draftId)}>
            Open change
          </button>
        )}
        {/* MPV-FR-BRYT: where the author shapes the set and creates the tasks. */}
        {featureId && (
          <button
            type="button"
            className="btn btn--ghost btn--sm"
            onClick={() => {
              // The sheet covers the document of the change request tab itself.
              store.closeReview(true);
              openFeatureChangeRequests(featureId, draftId ? unpublishedRowId(draftId) : null);
            }}
          >
            Open change requests
          </button>
        )}
      </div>
    );
  }
  // MPV-FR-MSOK: a milestone row links to its milestone.
  if (row.kind === "create_milestone" || row.kind === "modify_milestone") {
    const milestone = row.kind === "modify_milestone" ? row.fields.number : row.result?.milestoneNumber;
    const link = row.result?.milestoneUrl;
    const text = milestone === undefined ? null : `milestone ${milestone}`;
    return (
      <div className="pp-out">
        <span>Applied to GitHub</span>
        {edited && <EditedMark field="row" />}
        {text !== null &&
          (link ? (
            <a
              className="mono"
              href={link}
              onClick={(e) => {
                e.preventDefault();
                openLink(link);
              }}
            >
              {text}
              <Icon.ExternalLink size={11} aria-hidden="true" />
            </a>
          ) : (
            <span className="mono">{text}</span>
          ))}
      </div>
    );
  }
  const number = row.kind === "modify_issue" ? row.fields.number : row.result?.issueNumber;
  const url = row.result?.issueUrl;
  const ref = number === undefined ? null : `${host?.repository ? host.repository : ""}#${number}`;
  return (
    <div className="pp-out">
      <span>Applied to GitHub</span>
      {edited && <EditedMark field="row" />}
      {ref !== null &&
        (url ? (
          <a
            className="mono"
            href={url}
            onClick={(e) => {
              e.preventDefault();
              openLink(url);
            }}
          >
            {ref}
            <Icon.ExternalLink size={11} aria-hidden="true" />
          </a>
        ) : (
          <span className="mono">{ref}</span>
        ))}
    </div>
  );
}

export function RowFooter({
  proposal,
  row,
  status,
  refusal,
  reprepareRefusal,
  reprepareBusy,
  proposer,
  host,
  actions,
  edited = false,
}: {
  proposal: MapPlanProposal;
  row: MapPlanRow;
  status: RowStatus;
  refusal: string | null;
  reprepareRefusal: string | null;
  reprepareBusy: boolean;
  proposer: string | null;
  host: MapPlanHost | null;
  actions: FooterActions;
  /** MPV-FR-EDMK: whether the row has an edit. */
  edited?: boolean;
}) {
  const reasonId = useId();
  const refusalLine = refusal ? (
    <div className="pp-err" role="alert">
      <Icon.ErrorCircle size={12} aria-hidden="true" />
      <span>{refusal}</span>
    </div>
  ) : null;

  if (status === "applying") {
    return (
      <div className="pp-out">
        <StatusWord status="applying" />
        <span>Sending to GitHub</span>
      </div>
    );
  }
  if (status === "applied") {
    const notApproved = notApprovedText(row);
    return (
      <>
        {notApproved && <div className="pp-out">{notApproved}</div>}
        <Applied row={row} host={host} />
      </>
    );
  }
  if (status === "rejected") {
    return (
      <>
        {refusalLine}
        <div className="pp-act">
          <span className="pp-out">Rejected. Nothing was sent to GitHub.</span>
          <span className="pp-act__spacer" />
          <button type="button" className="btn btn--ghost btn--sm" onClick={actions.reopen}>
            Undo
          </button>
        </div>
      </>
    );
  }
  if (status === "failed") {
    const agent = proposer ? `@${proposer}` : "the agent";
    const pending = proposal.rows.some((r) => r.state === "waiting");
    const retryable = isRetryable(row);
    // MPV-FR-XNSC: the issue that a failed create made.
    const made = row.kind === "create_issue" ? row.progress?.issue : undefined;
    // MPV-FR-NOZO, MPR-FR-OMDY: GitHub can hold the issue or the milestone of
    // this create, so only a retry finds it; a re-prepare could make it twice.
    const unknownCreate =
      retryable && ((row.kind === "create_issue" && made === undefined) || row.kind === "create_milestone");
    return (
      <>
        <div className="pp-err" role="alert" data-testid="pp-failure">
          <Icon.ErrorCircle size={12} aria-hidden="true" />
          <span>
            {errorText(row)}
            {made && (
              <>
                {" "}
                <a
                  className="mono"
                  href={made.url}
                  data-testid="pp-orphan"
                  onClick={(e) => {
                    e.preventDefault();
                    openLink(made.url);
                  }}
                >
                  #{made.number}
                </a>{" "}
                {orphanSentence(made.projectItem)}
              </>
            )}
          </span>
        </div>
        {reprepareRefusal && (
          <div className="pp-err" role="alert">
            <span>{reprepareRefusal}</span>
          </div>
        )}
        <div className="pp-act">
          <span className="pp-act__spacer" />
          {unknownCreate ? null : proposal.reprepareRequestedAt ? (
            <span className="pp-out" data-testid="pp-reprepare-asked">
              {agent} was asked to prepare it again
            </span>
          ) : (
            <button
              type="button"
              className={retryable ? "btn btn--ghost btn--sm" : "btn btn--default btn--sm"}
              disabled={pending || reprepareBusy}
              aria-describedby={pending ? reasonId : undefined}
              onClick={actions.reprepare}
            >
              Ask {agent} to re-prepare
            </button>
          )}
          {retryable && (
            <button type="button" className="btn btn--primary btn--sm" onClick={actions.retry}>
              Retry
            </button>
          )}
          {pending && !unknownCreate && !proposal.reprepareRequestedAt && (
            <span id={reasonId} className="pp-sr-only">
              Decide every pending change first.
            </span>
          )}
        </div>
      </>
    );
  }

  // MPV-FR-FUQG / MPV-FR-YEIH: a row blocked by its parent cannot be accepted.
  const word = blockWord(row);
  const parentKey = row.blockedBy?.rowKey;
  const parent = parentKey ? proposal.rows.find((r) => r.key === parentKey) : undefined;
  const blocked = word === null ? null : parent ? `${word}: ${rowTitle(parent)}` : word;
  const close = row.kind === "modify_issue" ? row.fields.changes.find((c) => c.field === "close") : undefined;
  // MPV-FR-MSCL: the new state of a milestone is part of the name of Accept.
  const stateChange =
    row.kind === "modify_milestone" ? row.fields.changes.find((c) => c.field === "state") : undefined;
  return (
    <>
      {refusalLine}
      {blocked && (
        <div className="pp-out" id={reasonId}>
          {blocked}
        </div>
      )}
      {/* MPV-FR-WKWS: the tasks come later, when the author agrees with the set. */}
      {row.kind === "new_draft" && featureOfRow(row) && (
        <div className="pp-out" data-testid="pp-no-task">
          Accept creates a change. It creates no task.
        </div>
      )}
      <div className="pp-act">
        <button type="button" className="btn btn--ghost btn--sm btn--link" onClick={actions.discuss}>
          Discuss
          <Icon.ArrowRight size={12} aria-hidden="true" />
        </button>
        {edited && (
          <button type="button" className="btn btn--ghost btn--sm" onClick={actions.revertRow}>
            Revert row
          </button>
        )}
        <span className="pp-act__spacer" />
        <button type="button" className="btn btn--default btn--sm" onClick={actions.reject}>
          Reject
        </button>
        <button
          type="button"
          className="btn btn--primary btn--sm"
          disabled={blocked !== null}
          aria-describedby={blocked ? reasonId : undefined}
          aria-label={
            close
              ? `Accept: ${closedWord(close)}`
              : stateChange
                ? `Accept: milestone ${milestoneStateWord(stateChange)}`
                : undefined
          }
          onClick={actions.accept}
        >
          Accept
        </button>
      </div>
    </>
  );
}
