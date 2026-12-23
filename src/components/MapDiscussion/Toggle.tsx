/**
 * SMP-FR-WNLR: the **Discussion** toggle of the Map toolbar. It shows and hides
 * the Discussion column, or the discussion column of the issue view while that
 * view shows. It is an icon, and its name is its tooltip.
 *
 * SMP-FR-VDND: the split presets and the accelerator hint of the draft column
 * (`DDS-draft-discussion.md` DDS-FR-PNXR) lead the toggle while the column
 * shows, and stand down while it is hidden. A narrow tab hides the hint, and a
 * narrower one the presets too, so the toggle stays in view.
 */
import { useSyncExternalStore } from "react";

import type { SpecMapSessionStore } from "../../state/specMap/session";
import { RatioControl } from "../DraftDiscussion/RatioControl";
import { Icon } from "../icons";
import { commandHint } from "../../shortcutHint";

export function DiscussionToggle({
  store,
  presets = true,
  hint = true,
  issueView = false,
}: {
  store: SpecMapSessionStore;
  /** SMP-FR-VDND: false below a Map tab width of 1000px. */
  presets?: boolean;
  /** SMP-FR-VDND: false below a Map tab width of 1180px. */
  hint?: boolean;
  /** MIV-FR-TIRM: an issue view shows, so the toggle acts on its column. */
  issueView?: boolean;
}) {
  useSyncExternalStore(store.subscribe, store.getVersion);
  const { discussion, issueColumns } = store.snapshot();
  const { ratio } = discussion;
  const shown = issueView ? issueColumns.discussion : discussion.visible;
  return (
    <>
      {shown && presets && !issueView && (
        <span className="mdc-split" data-testid="map-discussion-split">
          <RatioControl ratio={ratio} onChange={store.setDiscussionRatio} />
          {hint && (
            // SNV-FR-OBPP: the key in the form of the platform.
            <kbd className="dds-kbd t-meta" title="Cycle the split">
              {commandHint("\\")}
            </kbd>
          )}
        </span>
      )}
      <button
        type="button"
        className="btn btn--ghost btn--sm btn--icon dds-discussion-toggle"
        aria-pressed={shown}
        aria-label="Discussion"
        title={shown ? "Hide discussion" : "Show discussion"}
        onClick={() =>
          issueView ? store.setIssueColumns({ discussion: !shown }) : store.setDiscussionVisible(!shown)
        }
      >
        <Icon.Comment size={14} />
      </button>
    </>
  );
}
