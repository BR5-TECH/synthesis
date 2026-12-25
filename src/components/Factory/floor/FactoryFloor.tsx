/**
 * The Factory Floor of the Dashboard (`FFL-factory-floor.md` FFL-FR-JDKN,
 * FFL-FR-SQHX; `FRG-factory-region.md` FRG-FR-NAOG): the one thread of the
 * project where the author drives the Factory, on the surface `floor` with no
 * subject.
 */
import { useEffect } from "react";

import { factoryColumn, factoryKindColumn, setColumnHidden } from "../../../state/discussionColumn";
import { requestedQueueProposal, useQueueProposalFocusVersion } from "../../../state/queueProposalFocus";
import type { FactoryDiscussionTarget, FactorySeesEntry } from "../../../types";
import { FactoryFloorColumn, type FloorBriefView } from "./FactoryFloorColumn";

/** FDS-FR-WLNJ: the target of the Factory Floor. */
export const FLOOR_TARGET: FactoryDiscussionTarget = { kind: "factory", surface: "floor", subject: null };

/** FDS-FR-XCBC: what the Floor knows it sees, while the context read refuses. */
const FALLBACK_SEES: FactorySeesEntry[] = [
  { kind: "brief", label: "brief", ref: null },
  { kind: "plan", label: "plan", ref: null },
  { kind: "inbox", label: "inbox", ref: null },
  { kind: "spend", label: "spend", ref: null },
  { kind: "isolation", label: "no source code", ref: null },
];

export function FactoryFloor({ hidden, brief }: { hidden: boolean; brief?: FloorBriefView }) {
  // INB-FR-LFYP: a queue proposal row of the inbox shows the Floor first.
  // The card of the proposal takes the focus itself.
  const focusVersion = useQueueProposalFocusVersion();
  useEffect(() => {
    if (requestedQueueProposal() !== null) setColumnHidden(factoryKindColumn("floor"), false);
  }, [focusVersion]);
  return (
    <FactoryFloorColumn
      target={FLOOR_TARGET}
      column={factoryColumn("floor")}
      selection={{}}
      fallbackSees={FALLBACK_SEES}
      hidden={hidden}
      focusSignal={0}
      noun="plan"
      ownerLabel="Factory Floor"
      subject="the plan"
      testId="factory-floor"
      brief={brief}
    />
  );
}
