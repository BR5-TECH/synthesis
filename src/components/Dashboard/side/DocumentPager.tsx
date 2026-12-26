/**
 * The documents of one comment in the side (`DSD-dashboard-side.md`
 * DSD-FR-UVLB, `DCC-decision-cards.md` DCC-FR-XVCS): `1 of 2`, with the next and
 * the previous document. The next one that has edits that wait opens after the
 * last edit of the shown one is decided.
 */
import { useEffect, useRef } from "react";

import { usePromptProposalReference } from "../../../state/promptProposals";
import type { Comment } from "../../../types";
import { Icon } from "../../icons";
import type { EditReference } from "../cards/EditsCard";
import { waitingOf } from "../cards/EditsCard";

/** The documents of the newest comment that holds edits of `path`. Empty for a comment with one document. */
export function documentsWith(comments: readonly Comment[], path: string): EditReference[] {
  for (let at = comments.length - 1; at >= 0; at -= 1) {
    const references = comments[at].attachments.flatMap((a) =>
      a.kind === "promptProposal" ? [{ proposalId: a.proposalId, artifactId: a.artifactId, path: a.path }] : [],
    );
    if (references.some((r) => r.path === path)) return references.length > 1 ? references : [];
  }
  return [];
}

/** The document to open after the one at `at`: the next one in order that waits, and then from the first. */
export function nextWaiting(counts: readonly number[], at: number): number | null {
  for (let step = 1; step < counts.length; step += 1) {
    const index = (at + step) % counts.length;
    if (counts[index] > 0) return index;
  }
  return null;
}

export function DocumentPager({
  documents,
  path,
  onShow,
}: {
  documents: readonly EditReference[];
  path: string;
  onShow: (path: string) => void;
}) {
  // The caller gives a new key for another comment, so the count of the calls stays the same.
  const readings = documents.map((d) => usePromptProposalReference(d.artifactId, d.proposalId)); // eslint-disable-line react-hooks/rules-of-hooks
  const counts = readings.map((r) => (r.kind === "known" ? waitingOf(r.proposal).length : 0));
  const at = documents.findIndex((d) => d.path === path);
  const waits = counts[at] ?? 0;
  const before = useRef({ path, waits });
  useEffect(() => {
    const was = before.current;
    before.current = { path, waits };
    if (was.path !== path || was.waits === 0 || waits > 0) return;
    const next = nextWaiting(counts, at);
    if (next !== null) onShow(documents[next].path);
  });
  const step = (by: number) => onShow(documents[(at + by + documents.length) % documents.length].path);
  return (
    <span className="dash-side__pager" data-testid="document-pager">
      <button type="button" className="btn btn--ghost btn--icon-sm" aria-label="Previous document" title="Previous document" onClick={() => step(-1)}>
        <Icon.CaretLeft size={14} />
      </button>
      <span>
        {at + 1} of {documents.length}
      </span>
      <button type="button" className="btn btn--ghost btn--icon-sm" aria-label="Next document" title="Next document" onClick={() => step(1)}>
        <Icon.CaretRight size={14} />
      </button>
    </span>
  );
}
