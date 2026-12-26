/**
 * What the author asks about in a document becomes the subject of the next
 * message of the Dashboard conversation (`DSD-dashboard-side.md` DSD-FR-OWCO,
 * DSD-FR-NELW, `DCR-draft-change-review.md` DCR-FR-JGBZ).
 */
import { setMessageSubject } from "../../../state/messageSubject";
import type { EmbeddedEditor } from "../../Editor/hunkHost";

const fileName = (path: string) => path.split("/").pop() ?? path;

/** The callbacks that turn an edit, a step of a drawing, or a passage into the subject of the next message. */
export function subjectRoutes(path: string, onSubject: () => void): Pick<EmbeddedEditor, "onDiscussHunk" | "onAskStep" | "onAskPassage"> {
  const name = fileName(path);
  return {
    onDiscussHunk: (hunk) => {
      setMessageSubject({
        label: hunk.title ? `${name}: ${hunk.title}` : `An edit in ${name}`,
        attachment: { kind: "proposalHunk", proposalId: hunk.proposalId, hunkId: hunk.hunkId, artifactId: path, path },
      });
      onSubject();
    },
    onAskStep: (asked) => {
      setMessageSubject({
        label: `${asked.diagramName}, ${asked.step.label}`,
        attachment: {
          kind: "proposalHunk",
          proposalId: asked.proposalId,
          hunkId: asked.hunkId,
          artifactId: path,
          path,
          step: asked.step,
        },
      });
      onSubject();
    },
    onAskPassage: (passage) => {
      const from = passage.section ? `${passage.section}, ${name}` : name;
      setMessageSubject({ label: from, quote: { text: passage.quote, from } });
      onSubject();
    },
  };
}
