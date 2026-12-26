/**
 * A document in the side of the Dashboard (`DSD-dashboard-side.md`
 * DSD-FR-POHR, DSD-FR-UUQS, DSD-FR-JRMR, DSD-FR-OWCO, DSD-FR-NELW): the
 * document column of its Editor tab, with the review in place. One edit session
 * serves the side and the tab, so nothing is lost between them.
 */
import { useEffect, useMemo } from "react";

import { artifactReviewKey, revealHunk, setFocusedHunk } from "../../../state/draftDiscussion";
import type { EditSessionStore } from "../../../state/editSessions";
import type { DecisionContext } from "../../../types/conversation";
import { Editor } from "../../Editor";
import type { EmbeddedEditor } from "../../Editor/hunkHost";
import { subjectRoutes } from "./subjectRoutes";

const fileName = (path: string) => path.split("/").pop() ?? path;

export function DocumentView({
  path,
  hunkId,
  sessions,
  agent,
  decidedAt,
  onSubject,
}: {
  path: string;
  /** The edit to show first, where a row of a card named one. */
  hunkId?: string;
  sessions: EditSessionStore;
  agent: string;
  decidedAt: DecisionContext;
  /** The composer has a new subject, so the focus goes to it. */
  onSubject: () => void;
}) {
  useEffect(() => {
    if (hunkId) revealHunk(artifactReviewKey(path), hunkId);
  }, [path, hunkId]);
  // DCC-FR-FVVS: the card marks an edit of the document that shows, and of no other one.
  useEffect(() => () => setFocusedHunk(artifactReviewKey(path), null), [path]);
  const embedded = useMemo<EmbeddedEditor>(
    () => ({ ...subjectRoutes(path, onSubject), lockWhileProposal: true, agentName: agent, decidedAt }),
    [path, onSubject, agent, decidedAt],
  );
  return (
    <div className="dash-document">
      <Editor key={path} artifactId={path} artifactName={fileName(path)} sessions={sessions} embedded={embedded} />
    </div>
  );
}
