/**
 * The card of a queue proposal below the agent comment that carries it
 * (`FFL-factory-floor.md` FFL-FR-KHTZ, FFL-FR-AQVJ, FFL-FR-ZZHR, FFL-FR-NPYF).
 *
 * **Accept** previews the change first and shows its effect on the order and
 * the new overlaps; **Confirm** then accepts the whole proposal. **Reject**
 * writes nothing to the plan. **Discuss** puts a quote of the title in the
 * reply composer. The card is the card of the discussion column
 * (DDS-FR-BRHN) with the three-letter chip of DDS-FR-MCUP.
 */
import { useEffect, useRef, useState } from "react";

import * as api from "../../../api";
import { logInfo, logWarn } from "../../../logging";
import { factoryErrorCode } from "../../../state/factoryErrors";
import { showFactoryDone, showFactoryRefusal } from "../../../state/factoryToasts";
import type { FactoryPlan } from "../../../state/factoryPlan";
import { clearQueueProposalFocus, requestedQueueProposal, useQueueProposalFocusVersion } from "../../../state/queueProposalFocus";
import type { FactorySurface, QueuePreview, QueueProposal } from "../../../types";
import { TypeChip } from "../../DraftDiscussion/stream/TypeChip";
import { changeFacts, changeTitle, previewLines, STALE_CARD } from "./floorModel";

export interface QueueProposalCardProps {
  proposal: QueueProposal;
  /** FOR-FR-UTFO: the revision of the plan that the decision is made against. */
  planRevision: string;
  plan: FactoryPlan | null;
  label: (itemId: string) => string;
  surface: FactorySurface;
  /** FFL-FR-ZZHR: Discuss puts this quote in the reply composer. */
  onDiscuss: (quote: string) => void;
  /** The decision changed the Factory state. */
  onDecided: () => void;
}

export function QueueProposalCard({ proposal, planRevision, plan, label, surface, onDiscuss, onDecided }: QueueProposalCardProps) {
  const [preview, setPreview] = useState<QueuePreview | null>(null);
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const ref = useRef<HTMLDivElement | null>(null);
  const title = changeTitle(proposal.change, label);

  // INB-FR-LFYP: a queue proposal row of the inbox focuses this card.
  const focusVersion = useQueueProposalFocusVersion();
  useEffect(() => {
    if (requestedQueueProposal() !== proposal.id) return;
    ref.current?.scrollIntoView?.({ block: "nearest" });
    ref.current?.focus();
    clearQueueProposalFocus(proposal.id);
  }, [focusVersion, proposal.id]);

  // FFL-FR-AQVJ: the effect first.
  const accept = async () => {
    setBusy(true);
    setNotice(null);
    try {
      setPreview(await api.previewQueueChange(proposal.change));
    } catch (e) {
      logWarn(["frontend"], "queue proposal preview refused", { surface, code: factoryErrorCode(e) });
      showFactoryRefusal("Proposal not previewed", e);
    } finally {
      setBusy(false);
    }
  };

  // FFL-FR-AQVJ / FFL-FR-ZZHR / FFL-FR-NPYF.
  const decide = async (decision: "accept" | "reject") => {
    setBusy(true);
    setNotice(null);
    try {
      await api.decideQueueProposal(proposal.id, decision, planRevision);
      logInfo(["frontend"], "queue proposal decided", { surface, decision, outcome: "decided" });
      showFactoryDone(decision === "accept" ? "Proposal accepted" : "Proposal rejected");
      setPreview(null);
      onDecided();
    } catch (e) {
      const code = factoryErrorCode(e);
      logWarn(["frontend"], "queue proposal decision refused", { surface, decision, outcome: code });
      // FFL-FR-ZZHR: a stale plan shows on the card, and the proposal stays.
      if (code === "stale_plan") setNotice(STALE_CARD);
      else showFactoryRefusal(decision === "accept" ? "Proposal not accepted" : "Proposal not rejected", e);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div
      ref={ref}
      tabIndex={-1}
      className="dds-question fac-qp"
      role="group"
      aria-label={`Queue proposal: ${title}`}
      data-testid={`queue-proposal-${proposal.id}`}
    >
      <div className="fac-qp__head">
        <TypeChip kind="proposal" />
        <span className="fac-qp__title">{title}</span>
      </div>
      <p className="fac-qp__facts">{changeFacts(proposal.change, label, plan)}</p>
      {preview && (
        <div className="fac-qp__preview" role="status" data-testid="queue-proposal-preview">
          {previewLines(preview, label).map((line) => (
            <p key={line} className="fac-qp__preview-line">
              {line}
            </p>
          ))}
        </div>
      )}
      {notice && (
        <p className="fac-qp__notice" role="alert">
          {notice}
        </p>
      )}
      <div className="fac-qp__actions">
        {preview ? (
          <>
            <button type="button" className="btn btn--primary btn--sm" disabled={busy} onClick={() => void decide("accept")}>
              Confirm
            </button>
            <button type="button" className="btn btn--ghost btn--sm" disabled={busy} onClick={() => setPreview(null)}>
              Cancel
            </button>
          </>
        ) : (
          <>
            <button type="button" className="btn btn--sm" disabled={busy} onClick={() => void accept()}>
              Accept
            </button>
            <button type="button" className="btn btn--ghost btn--sm" disabled={busy} onClick={() => void decide("reject")}>
              Reject
            </button>
            <button type="button" className="btn btn--ghost btn--sm" onClick={() => onDiscuss(`> ${title}\n\n`)}>
              Discuss
            </button>
          </>
        )}
      </div>
    </div>
  );
}
