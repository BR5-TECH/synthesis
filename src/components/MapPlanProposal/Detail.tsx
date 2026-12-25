/**
 * MPV-FR-WQWG: the detail of the selected row: its identity, its title, its
 * field changes, its body diff, and its footer.
 */
import type { MapPlanProposal, MapPlanRow } from "../../types";
import { itemNameOfRow, type RowStatus } from "../../state/mapPlan/derive";
import { BodyDiffView } from "./BodyDiff";
import { EditableFields, HeadingEdit } from "./EditFields";
import { EditContext, EditedMark, type EditContextValue } from "./editContext";
import { Fields } from "./Fields";
import type { MapPlanHost } from "./host";
import { OpBadge, RowKind, RowRef, StatusWord } from "./parts";
import { RowFooter, type FooterActions } from "./RowFooter";

/** MPV-FR-NMYT: the reference of a changed row selects its item on the canvas. */
function DetailRef({ row, host }: { row: MapPlanRow; host: MapPlanHost | null }) {
  if (row.kind === "modify_issue" && host?.itemOnCanvas(row.fields.number)) {
    const number = row.fields.number;
    return (
      <button
        type="button"
        className="pp-ref pp-ref--link"
        title={`Select #${number} on the canvas`}
        onClick={() => host.selectItem(number)}
        data-testid="pp-detail-ref"
      >
        #{number}
      </button>
    );
  }
  return <RowRef row={row} />;
}

export function Detail({
  proposal,
  row,
  status,
  refusal,
  reprepareRefusal,
  reprepareBusy,
  proposer,
  host,
  actions,
  edit,
  discard,
  noChange,
}: {
  /** MPV-FR-EDDV: the proposal and the row as they would be after the draft edits. */
  proposal: MapPlanProposal;
  row: MapPlanRow;
  status: RowStatus;
  refusal: string | null;
  reprepareRefusal: string | null;
  reprepareBusy: boolean;
  proposer: string | null;
  host: MapPlanHost | null;
  actions: FooterActions;
  edit: EditContextValue;
  /** MPV-FR-UPDS: the notice that an update of the agent discarded the edit of this row. */
  discard: string | null;
  /** MPV-FR-NCHG: a changed issue that has no field left. */
  noChange: boolean;
}) {
  // An applied row shows its mark in the footer (MPV-FR-PIQU).
  const edited = edit.edited.length > 0;
  const itemName = itemNameOfRow(proposal, row);
  return (
    <EditContext.Provider value={edit}>
    <div className="pp-detail" data-testid="pp-detail" data-row={row.key}>
      <div className="pp-detail__scroll">
        <div>
          <div className="pp-detail__id">
            <RowKind row={row} host={host} />
            <DetailRef row={row} host={host} />
            <OpBadge row={row} />
            <StatusWord status={status} />
            {edited && <EditedMark field="row" />}
          </div>
          <HeadingEdit row={row} />
          {/* MPV-FR-LOYY, MPV-FR-EWRH: the item that the change is a change request of. */}
          {itemName !== null && <p className="pp-detail__item">Change request of {itemName}</p>}
        </div>
        {discard && (
          <div className="pp-note" role="status" data-testid="pp-discarded">
            {discard}
          </div>
        )}
        {/* MPV-FR-FLED: a new change edits its name and its prompt beside each; its order is read-only. */}
        {edit.editable && row.kind !== "new_draft" ? (
          <EditableFields row={row} />
        ) : (
          <Fields proposal={proposal} row={row} />
        )}
        {noChange && status === "pending" && (
          <div className="pp-note" data-testid="pp-no-change">
            No field is left to change. Accept sends nothing to GitHub.
          </div>
        )}
        <BodyDiffView row={row} />
      </div>
      <div className="pp-detail__foot">
        <RowFooter
          proposal={proposal}
          row={row}
          status={status}
          refusal={refusal}
          reprepareRefusal={reprepareRefusal}
          reprepareBusy={reprepareBusy}
          proposer={proposer}
          host={host}
          actions={actions}
          edited={edit.edited.length > 0}
        />
      </div>
    </div>
    </EditContext.Provider>
  );
}
