/**
 * The edit of a row in the detail (`MPV-map-proposal-review.md` MPV-FR-FLED):
 * what the editors of the detail share, and the **Edited** mark.
 */
import { createContext, useContext } from "react";

import type { GithubPlanIssueDetail, MapPlanProposal, MapPlanRow, PlanCatalog, RowEdits } from "../../types";
import type { EditField } from "../../state/mapPlan/edits";
import type { MapPlanReviewStore } from "../../state/mapPlan/reviewStore";
import { Icon } from "../icons";

export interface EditContextValue {
  store: MapPlanReviewStore;
  discussionId: string;
  proposalId: string;
  /** The proposal as it would be after the draft edits (MPV-FR-EDDV). */
  proposal: MapPlanProposal;
  /** The row with the values of the agent. */
  agentRow: MapPlanRow;
  /** MPV-FR-RWED: whether the row can be edited now. */
  editable: boolean;
  /** MPV-FR-EDMK: the fields whose value differs from the agent's value. */
  edited: readonly EditField[];
  catalog: PlanCatalog | null | undefined;
  base: GithubPlanIssueDetail | null;
  /** The draft edits of the row, as held. */
  draft: RowEdits | undefined;
}

export const EditContext = createContext<EditContextValue | null>(null);

export function useEdit(): EditContextValue | null {
  return useContext(EditContext);
}

/** MPV-FR-EDMK: the mark of an edit: a word and an icon, never a colour alone. */
export function EditedMark({ field }: { field?: EditField | "row" }) {
  return (
    <span className="pp-edited" data-testid={field === "row" || field === undefined ? "pp-edited-row" : "pp-edited"} data-field={field}>
      <Icon.Notes size={11} aria-hidden="true" />
      Edited
    </span>
  );
}
