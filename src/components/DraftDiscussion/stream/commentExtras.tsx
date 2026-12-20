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
