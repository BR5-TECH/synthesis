/**
 * What a host of the board gives the issue view (`MIV-map-issue-view.md`), and
 * what the view gives back to the parts a host draws.
 */
import type { ReactNode } from "react";

import type { FlowItem } from "../../../state/flowDocument";
import { initialIssueColumns, type IssueColumnsState } from "../../../state/specMap/issueColumns";

/** What the parts of a host can ask of the issue view. */
export interface IssueViewContext {
  /** MIV-FR-PGEC / MIV-FR-ZQAX: select an item, show it, and open its issue view. */
  showItem: (itemId: string) => void;
  /** FLO-FR-ULEM: open a tracker item through `"open tracker link (url)"`. */
  openTracker: (url: string) => void;
}

/** The parts a host adds to the issue view of one item. */
export interface IssueViewParts {
  /** MIV-FR-POMI: the claim, retry, or graduate action in the header. */
  actions?: ReactNode;
  /** MIV-FR-VHDP / SDL-FR-KNOP: the **Specs** field at the end of the sidebar. */
  specs?: ReactNode;
  /** MIV-FR-XMMS: the **Sub-issues** section and **Add existing issue**. */
  below?: ReactNode;
}

/** MIV-FR-THGX: the side columns of the view, which the host keeps for the author. */
export interface IssueViewColumns extends IssueColumnsState {
  onChange: (patch: Partial<IssueColumnsState>) => void;
}

/** The columns of a board whose host keeps no state for them. */
export const START_COLUMNS: IssueViewColumns = { ...initialIssueColumns(), onChange: () => undefined };

/** MIV-FR-ZXWQ: the discussion of one item. */
export interface IssueViewDiscussion {
  itemId: string;
  /** MIV-FR-UQFX: the messages in the open threads of the item. */
  count: number;
  column: ReactNode;
}

/**
 * MIV-FR-PMCA: the descriptions that the author changed and did not save, by
 * item, each with the text that it started from.
 */
export type UnsavedTexts = Map<string, { text: string; base: string }>;

/** MIV-FR-SVXH .. MIV-FR-ITSA: the host of the issue view of a board. */
export interface IssueViewHost {
  parts?: (item: FlowItem, context: IssueViewContext) => IssueViewParts;
  /** MIV-FR-QVSU: the columns that show. Absent, the view keeps the start state. */
  columns?: IssueViewColumns;
  /** MIV-FR-PMCA: where the unsaved text lives, so a new mount of the canvas shows it again. */
  texts?: UnsavedTexts;
  /** MIV-FR-LSAS: whether the Factory approved an item. */
  approved?: (itemId: string) => boolean;
  /** Whether the host gives a discussion for each item that opens. */
  hasDiscussion?: boolean;
  /** MIV-FR-ZXWQ: the discussion of the open item. */
  discussion?: IssueViewDiscussion;
  /** MIV-FR-ITSA: the review sheet shows, so no issue view shows. */
  blocked?: boolean;
  /** MIV-FR-RPAU: the item whose issue view was open when the canvas last unmounted. */
  initialOpen?: string | null;
  /** MIV-FR-RPAU: each change of the open issue view. */
  onOpenChange?: (itemId: string | null) => void;
}
