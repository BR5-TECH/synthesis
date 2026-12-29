/**
 * A document in the side of the Dashboard (`DSD-dashboard-side.md`
 * DSD-FR-POHR, DSD-FR-UUQS, DSD-FR-JRMR, DSD-FR-OWCO, DSD-FR-NELW): the
 * document column of its Editor tab, with the review in place. One edit session
 * serves the side and the tab, so nothing is lost between them.
 */
import { useEffect, useMemo } from "react";

import { artifactReviewKey, revealHunk } from "../../../state/taskDiscussion";
import type { EditSessionStore } from "../../../state/editSessions";
import type { DecisionContext } from "../../../types/conversation";
import { editorImageHost } from "../../documentImages";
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
  const embedded = useMemo<EmbeddedEditor>(
    () => ({ ...subjectRoutes(path, onSubject), lockWhileProposal: true, agentName: agent, decidedAt }),
    [path, onSubject, agent, decidedAt],
  );
  // EDT-FR-OFQM: the images of the file.
  const imageHost = useMemo(() => editorImageHost(path), [path]);
  return (
    <div className="dash-document">
      <Editor
        key={path}
        artifactId={path}
        artifactName={fileName(path)}
        sessions={sessions}
        embedded={embedded}
        imageHost={imageHost}
      />
    </div>
  );
}
