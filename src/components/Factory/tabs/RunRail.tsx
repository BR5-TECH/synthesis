/**
 * The runs rail of the run tab (`FRT-factory-run-tab.md` FRT-FR-VPNQ,
 * FRT-FR-RXBH, FRT-FR-TTJR, FRT-FR-MZIA): the Factory runs of one milestone,
 * and the items of the milestone that wait, each with its reason in words.
 */
import type { GraduationCapacity } from "../../../types";
import { citation, isAdhoc } from "./tabModel";
import { railBadge, railBadgeClass, railLine, type RailRow, type WaitingRow } from "./frtModel";

export function RunRail({
  milestoneName,
  capacity,
  rows,
  waiting,
  selectedRunId,
  label,
  titleOf,
  now,
  onSelect,
}: {
  milestoneName: string;
  capacity: GraduationCapacity | null;
  rows: readonly RailRow[];
  waiting: readonly WaitingRow[];
  selectedRunId: string;
  label: (id: string) => string;
  titleOf: (id: string) => string;
  now: Date;
  onSelect: (runId: string) => void;
}) {
  const slots =
    capacity === null
      ? null
      : capacity.limit === "unlimited"
        ? `${capacity.inUse} ${capacity.inUse === 1 ? "slot" : "slots"} in use`
        : `${capacity.inUse} of ${capacity.limit} slots`;
  return (
    <aside className="fac-run__rail" aria-label="Runs of the milestone" data-testid="frt-rail">
      <div className="fac-run__rail-head">
        <span className="t-eyebrow">Runs · {milestoneName}</span>
        {slots && <span className="fac-run__slots">{slots}</span>}
      </div>
      <ul className="fac-run__rows" role="listbox" aria-label="Factory runs">
        {rows.map(({ item, run }) => {
          const badge = railBadge(run, item);
          return (
            <li key={run.id}>
              <button
                type="button"
                role="option"
                aria-selected={run.id === selectedRunId}
                className="fac-run__row"
                data-testid={`frt-rail-${run.id}`}
                onClick={() => onSelect(run.id)}
              >
                <span className="fac-run__row-head">
                  <span className={railBadgeClass(badge)}>{badge}</span>
                  <span className="fac-run__cite">{citation(item, label(item.itemId))}</span>
                  {isAdhoc(item) && <span className="badge badge--warn">off-HLD</span>}
                </span>
                <span className="fac-run__row-title">{titleOf(item.itemId)}</span>
                <span className="fac-run__row-line">{railLine(run, now)}</span>
              </button>
            </li>
          );
        })}
      </ul>
      {waiting.length > 0 && (
        <section className="fac-run__waiting" aria-label="Waiting" data-testid="frt-waiting">
          <p className="t-eyebrow">Waiting</p>
          {waiting.map((w) => (
            <div key={w.item.itemId} className="fac-run__wait">
              <span className="fac-run__row-head">
                <span className="badge">{w.badge}</span>
                <span className="fac-run__cite">{citation(w.item, label(w.item.itemId))}</span>
                {isAdhoc(w.item) && <span className="badge badge--warn">off-HLD</span>}
              </span>
              <span className="fac-run__row-title">{titleOf(w.item.itemId)}</span>
              <span className="fac-run__row-line">{w.reason}</span>
            </div>
          ))}
        </section>
      )}
    </aside>
  );
}
