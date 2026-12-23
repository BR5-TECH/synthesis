/**
 * The two side columns of the issue view, as the map session holds them
 * (`MIV-map-issue-view.md` MIV-FR-QVSU, MIV-FR-BYHD). They belong to the
 * author, not to an item.
 */

/** MIV-FR-BYHD: the width of the discussion column in pixels: its start and its limits. */
export const ISSUE_DISCUSSION_WIDTH = { start: 360, min: 280, max: 640 } as const;

export interface IssueColumnsState {
  /** The properties column shows. */
  properties: boolean;
  /** The discussion column shows. */
  discussion: boolean;
  /** The width of the discussion column, in pixels. */
  discussionWidth: number;
}

export function initialIssueColumns(): IssueColumnsState {
  return { properties: true, discussion: false, discussionWidth: ISSUE_DISCUSSION_WIDTH.start };
}

/** MIV-FR-BYHD: the width within its limits. */
export function clampDiscussionWidth(width: number): number {
  return Math.round(Math.min(ISSUE_DISCUSSION_WIDTH.max, Math.max(ISSUE_DISCUSSION_WIDTH.min, width)));
}
