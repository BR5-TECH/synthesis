/**
 * The dock of the Factory Floor on the Dashboard (`FRG-factory-region.md`
 * FRG-FR-NAOG, FRG-FR-ICHO): the split of `DDS-draft-discussion.md`
 * DDS-FR-PNXR between the Dashboard and the Floor column, and its controls.
 * While the column is hidden, the Dashboard takes the full width and leaves no
 * gap.
 */
import type { ReactNode } from "react";

import { Splitter } from "../../DraftDiscussion/Splitter";
import { SplitControls } from "../../DraftDiscussion/SplitControls";
import { gridTemplate } from "../../DraftDiscussion/ratio";
import type { useDiscussionSplit } from "../../DraftDiscussion/useDiscussionSplit";
import { FactoryFloor } from "./FactoryFloor";
import type { FloorBriefView } from "./FactoryFloorColumn";

type Split = ReturnType<typeof useDiscussionSplit>;

/** FRG-FR-ICHO: the presets and the toggle, at the trailing end of the region header. */
export function FloorControls({ split }: { split: Split }) {
  return (
    <span className="fac-floor-controls">
      <SplitControls
        ratio={split.view.ratio}
        hidden={split.view.hidden}
        onRatioChange={split.setRatio}
        onToggle={split.toggleDiscussion}
        toggleTestId="floor-toggle"
      />
    </span>
  );
}

/**
 * The Dashboard is the first child in each state, so it is never mounted
 * again when the region appears: the Floor joins beside it while the Factory
 * region shows (`shown`), and the Dashboard takes the full width otherwise.
 */
export function FloorDock({ split, shown, brief, children }: {
  split: Split;
  shown: boolean;
  /** FFL-FR-VFDN: the saved view of the brief. */
  brief?: FloorBriefView;
  children: ReactNode;
}) {
  const open = shown && !split.view.hidden;
  return (
    <div
      className="dds-split fac-floor-dock"
      ref={split.splitRef}
      style={{ gridTemplateColumns: open ? gridTemplate(split.view.ratio) : "1fr" }}
      data-discussion={open ? "shown" : "hidden"}
      data-testid="floor-dock"
    >
      {children}
      {shown && (
        <Splitter ratio={split.view.ratio} onChange={split.setRatio} boundsRef={split.splitRef} hidden={split.view.hidden} />
      )}
      {shown && <FactoryFloor hidden={split.view.hidden} brief={brief} />}
    </div>
  );
}
