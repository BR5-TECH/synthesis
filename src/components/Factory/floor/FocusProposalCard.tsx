/** The card of a focus proposal below the comment that carries its reason (FFL-FR-NFED). */
import { useEffect, useRef, useState } from "react";

import * as api from "../../../api";
import { logInfo, logWarn } from "../../../logging";
import { factoryErrorCode } from "../../../state/factoryErrors";
import { showFactoryDone, showFactoryRefusal } from "../../../state/factoryToasts";
import { clearQueueProposalFocus, requestedQueueProposal, useQueueProposalFocusVersion } from "../../../state/queueProposalFocus";
import type { FocusProposal } from "../../../types/factoryBrief";
import type { DecisionContext } from "../../../types/conversation";
import { TypeChip } from "../../DraftDiscussion/stream/TypeChip";

export function FocusProposalCard({ proposal, label, decidedAt, onDecided }: {
  proposal: FocusProposal;
  label: (itemId: string) => string;
  /** DCC-FR-JRZT: where the author decides. */
  decidedAt?: DecisionContext;
  onDecided: () => void;
}) {
  const [busy, setBusy] = useState(false);
  const ref = useRef<HTMLDivElement | null>(null);
  // INB-FR-LFYP: a focus proposal row of the inbox focuses this card.
  const focusVersion = useQueueProposalFocusVersion();
  useEffect(() => {
    if (requestedQueueProposal() !== proposal.id) return;
    ref.current?.scrollIntoView?.({ block: "nearest" });
    ref.current?.focus();
    clearQueueProposalFocus(proposal.id);
  }, [focusVersion, proposal.id]);
  const decide = async (decision: "accept" | "reject") => {
    setBusy(true);
    try {
      await api.decideFocusProposal(proposal.id, decision, decidedAt);
      logInfo(["frontend"], "focus proposal decided", { decision });
      showFactoryDone(decision === "accept" ? "Goal changed" : "Goal kept");
      onDecided();
    } catch (e) {
      logWarn(["frontend"], "focus proposal decision refused", { decision, code: factoryErrorCode(e) });
      showFactoryRefusal("Goal proposal not decided", e);
      setBusy(false);
    }
  };
  return (
    <div ref={ref} tabIndex={-1} className="dds-question fac-qp" role="group" aria-label="Goal proposal" data-testid="focus-proposal-card">
      <div className="fac-qp__head">
        <TypeChip kind="proposal" />
        <span className="fac-qp__title">Set the goal</span>
      </div>
      <p className="fac-focus__text">{proposal.text}</p>
      {proposal.itemIds.length > 0 && <p className="fac-qp__facts">{proposal.itemIds.map(label).join(", ")}</p>}
      <div className="fac-qp__actions">
        <button type="button" className="btn btn--primary btn--sm" disabled={busy} onClick={() => void decide("accept")}>
          Accept
        </button>
        <button type="button" className="btn btn--ghost btn--sm" disabled={busy} onClick={() => void decide("reject")}>
          Reject
        </button>
      </div>
    </div>
  );
}
