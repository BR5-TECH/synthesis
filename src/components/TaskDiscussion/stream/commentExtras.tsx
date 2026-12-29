/**
 * What a host of the discussion column draws below the body of one comment
 * (`FFL-factory-floor.md` FFL-FR-KHTZ, FFL-FR-OWSW): the Factory Floor draws a
 * queue proposal card and a pause state row there. Each other host gives
 * nothing, so the column draws nothing more.
 */
import { createContext, useContext, type ReactNode } from "react";

import type { Comment } from "../../../types";

export type CommentExtrasRender = (comment: Comment) => ReactNode;

const CommentExtrasContext = createContext<CommentExtrasRender | null>(null);

export const CommentExtrasProvider = CommentExtrasContext.Provider;

export function CommentExtras({ comment }: { comment: Comment }) {
  const render = useContext(CommentExtrasContext);
  return render ? <>{render(comment)}</> : null;
}

/**
 * DCC-FR-UFFJ: what a host draws in place of the row of a change reference. The
 * Dashboard conversation draws the card of the edits there. Null keeps the row.
 */
export type ChangeCardRender = (comment: Comment, proposalId: string) => ReactNode | null;

const ChangeCardContext = createContext<ChangeCardRender | null>(null);

export const ChangeCardProvider = ChangeCardContext.Provider;

export const useChangeCard = (): ChangeCardRender | null => useContext(ChangeCardContext);

/**
 * DSH-FR-JIHZ: how a host names the messages. The Dashboard conversation says
 * **You** for the author, gives the clock time, because each day has its line,
 * sets the mark of the agent before its name, and puts the count of its tools beside
 * the time (CTA-FR-PLDV).
 */
export interface StreamNames {
  own: string;
  /** The nickname of the default agent, whose role is not shown. */
  agent: string;
  timeOf: (iso: string) => string;
  agentMark: ReactNode;
  /** DSH-FR-CBGK: the words of the line of a day. */
  dayOf: (iso: string) => string;
  /** DSH-FR-NUTW: the line of the cut, above the line of the first shown day, and when the last hidden message was written. */
  cut: { line: ReactNode; at: string } | null;
}

const StreamNamesContext = createContext<StreamNames | null>(null);

export const StreamNamesProvider = StreamNamesContext.Provider;

export const useStreamNames = (): StreamNames | null => useContext(StreamNamesContext);
