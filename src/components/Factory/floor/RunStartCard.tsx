/**
 * The card of a start proposal below the agent comment that carries it
 * (`FFL-factory-floor.md` FFL-FR-MFIK, FFL-FR-WXOM, FFL-FR-LGYS).
 *
 * The card starts no run. **Review start…** opens the batch decision with the
 * items that are ready now, and only its primary action starts them. The card
 * keeps no decision: each status word comes from the Factory state.
 */
import { logInfo } from "../../../logging";
import { openBatchDecision } from "../../../state/batchDecision";
import type { FactoryState, FactorySurface } from "../../../types";
import { TypeChip } from "../../TaskDiscussion/stream/TypeChip";
import { needsStart, statusWord } from "../queueModel";
import { citation } from "../tabs/tabModel";

/** FFL-FR-LGYS: the words of a proposal with nothing to start. */
export const NOTHING_READY = "none of them is ready now";

export interface RunStartCardProps {
  itemIds: string[];
  /** The Factory state, or null while it is not read. */
  factory: FactoryState | null;
  label: (itemId: string) => string;
  surface: FactorySurface;
  /** FFL-FR-WXOM: Discuss puts this quote in the reply composer. */
  onDiscuss: (quote: string) => void;
}

export function RunStartCard({ itemIds, factory, label, surface, onDiscuss }: RunStartCardProps) {
  // Two features can each hold a T1, so an item shows with its HLD citation, as in the batch decision.
  const cited = (id: string) => {
    const item = factory?.items.find((i) => i.itemId === id);
    return item ? citation(item, label(id)) : label(id);
  };
  const title = itemIds.length === 1 ? `Start ${cited(itemIds[0])}` : `Start ${itemIds.length} tasks`;
  const items = itemIds.map((id) => ({ id, item: factory?.items.find((i) => i.itemId === id) ?? null }));
  const ready = items.filter(({ item }) => item !== null && needsStart(item)).map(({ id }) => id);

  const review = () => {
    logInfo(["frontend"], "start proposal reviewed", { surface, count: ready.length });
    openBatchDecision(ready);
  };

  const discuss = () => onDiscuss(`> ${title}\n\n`);
  if (factory && ready.length === 0) {
    return (
      <p className="fac-floor__line" data-testid="run-start-card">
        {title}: {itemIds.length === 1 ? "it is not ready now" : NOTHING_READY}
        <button type="button" className="dash-link" onClick={discuss}>
          Discuss
        </button>
      </p>
    );
  }

  return (
    <div className="dds-question fac-qp" role="group" aria-label={`Start proposal: ${title}`} data-testid="run-start-card">
      <div className="fac-qp__head">
        <TypeChip kind="proposal" />
        <span className="fac-qp__title">{title}</span>
      </div>
      {factory &&
        items.map(({ id, item }) => (
          <p key={id} className="fac-qp__facts">
            {cited(id)} · {item ? statusWord(item, cited) : "not in the plan"}
          </p>
        ))}
      <div className="fac-qp__actions">
        <button type="button" className="btn btn--sm" disabled={factory === null} onClick={review}>
          Review start…
        </button>
        <button type="button" className="btn btn--ghost btn--sm" onClick={discuss}>
          Discuss
        </button>
      </div>
    </div>
  );
}
