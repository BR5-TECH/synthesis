/**
 * The implementation queue in the side of the Dashboard
 * (`IMQ-implementation-queue.md`). It opens on demand alone, and it changes
 * nothing but the pause of new runs.
 */
import { useCallback, useEffect } from "react";

import * as api from "../../../api";
import * as events from "../../../events";
import { logDebug, logInfo, logWarn } from "../../../logging";
import { listenProject } from "../../../projectEvents";
import { factoryErrorCode } from "../../../state/factoryErrors";
import { showFactoryRefusal } from "../../../state/factoryToasts";
import type { FactoryState } from "../../../types";
import { useFactoryLoad } from "../../Factory/useFactoryLoad";
import { Mark } from "../line/LineTrack";
import { mergedRows, startOfDay, type QueueRow, type WorkQueueInput, type WorkQueueModel } from "./queueModel";
import { useKept } from "./useKept";

/** IMQ-FR-DQBT. */
const CUT = 10;

function Row({ row, position, onOpen }: { row: QueueRow; position?: number; onOpen: (itemId: string) => void }) {
  return (
    <li>
      <button type="button" className="dash-queue__row" onClick={() => onOpen(row.itemId)}>
        <span className="dash-queue__at">{position}</span>
        <Mark kind={row.mark} />
        <span className="dash-queue__name">
          {row.name}
          {row.place && <small>{row.place}</small>}
        </span>
        <span className="dash-queue__next" data-tone={row.next === "start it" ? "you" : row.mark} title={row.next}>
          {row.next}
        </span>
      </button>
    </li>
  );
}

export function ImplementationQueue({
  queue,
  input,
  now,
  paused,
  error,
  onRetry,
  onState,
  onOpen,
  onOpenWaits,
}: {
  queue: WorkQueueModel;
  input: WorkQueueInput;
  now: Date;
  paused: boolean;
  /** DSH-FR-18: why the state could not be read, or null. */
  error: string | null;
  onRetry: () => void;
  onState: (state: FactoryState) => void;
  onOpen: (itemId: string) => void;
  onOpenWaits: () => void;
}) {
  const since = startOfDay(now);
  const follow = ["factory", "run"] as const;
  const capacity = useFactoryLoad("graduation_capacity", api.getGraduationCapacity, { enabled: true, events: follow });
  const brief = useFactoryLoad("merged_today", () => api.getFactoryBrief(since), { enabled: true, key: since, events: follow });
  const { refresh: readCapacity } = capacity;
  const { refresh: readBrief } = brief;
  const readOwn = useCallback(() => {
    readCapacity();
    readBrief();
  }, [readCapacity, readBrief]);
  useEffect(() => {
    const pending = [
      listenProject(events.DELIVERY_SOURCE_CHANGED, readOwn),
      listenProject(events.GITHUB_DELIVERY_PLAN_CHANGED, readOwn),
    ];
    return () => pending.forEach((p) => void p.then((un) => un()).catch(() => {}));
  }, [readOwn]);

  const [whole, setWhole] = useKept("queue:whole", false);
  const [showMerged, setShowMerged] = useKept("queue:merged", false);
  const merged = mergedRows(input, brief.data);
  const failed = error ?? capacity.error ?? brief.error;

  const setPaused = async (name: string, act: () => Promise<FactoryState>, refusal: string) => {
    try {
      const next = await act();
      logInfo(["frontend"], name, { outcome: "done", from: "work queue" });
      onState(next);
    } catch (e) {
      logWarn(["frontend"], name, { outcome: factoryErrorCode(e), from: "work queue" });
      showFactoryRefusal(refusal, e);
    }
  };
  const open = (itemId: string) => {
    logDebug(["frontend"], "work queue row opened", {});
    onOpen(itemId);
  };

  const slots = capacity.data
    ? capacity.data.limit === "unlimited"
      ? `${capacity.data.inUse} slots`
      : `${capacity.data.inUse} of ${capacity.data.limit} slots`
    : null;

  return (
    <div className="dash-queue" data-testid="work-queue-side">
      {failed && (
        <p className="dash-queue__failed" role="alert">
          A part of the queue could not be read. {failed}{" "}
          <button
            type="button"
            className="dash-link"
            onClick={() => {
              onRetry();
              readOwn();
            }}
          >
            Try again
          </button>
        </p>
      )}
      <section aria-label="Running now">
        <div className="dash-queue__head">
          <h3 className="dash-queue__title">Running now</h3>
          {slots && <span>{slots}</span>}
          <button
            type="button"
            className="btn btn--ghost btn--sm"
            onClick={() =>
              void (paused
                ? setPaused("new runs resumed", api.resumeFactory, "New runs were not resumed")
                : setPaused("new runs paused", () => api.pauseFactory("author"), "New runs were not paused"))
            }
          >
            {paused ? "Resume new runs" : "Pause new runs"}
          </button>
        </div>
        {queue.running.length === 0 ? (
          <p className="dash-queue__none">Nothing runs now.</p>
        ) : (
          <ul>
            {queue.running.map((row) => (
              <Row key={row.itemId} row={row} onOpen={open} />
            ))}
          </ul>
        )}
      </section>
      <section aria-label="Next, in this order">
        <div className="dash-queue__head">
          <h3 className="dash-queue__title">Next, in this order</h3>
        </div>
        {queue.next.length === 0 ? (
          <p className="dash-queue__none">No approved work waits.</p>
        ) : (
          <ul>
            {queue.next.slice(0, whole ? undefined : CUT).map((row, at) => (
              <Row key={row.itemId} row={row} position={at + 1} onOpen={open} />
            ))}
          </ul>
        )}
        {queue.next.length > CUT && (
          // The button stays, so the focus does not go with it.
          <button type="button" className="dash-queue__more" aria-expanded={whole} onClick={() => setWhole((held) => !held)}>
            {whole ? "Show fewer" : `${queue.next.length - CUT} more`}
          </button>
        )}
      </section>
      {queue.waits.length > 0 && (
        <button type="button" className="dash-queue__fold" onClick={onOpenWaits}>
          Waits for you, not in the queue <span>{queue.waits.join(" · ")}</span>
        </button>
      )}
      {merged.length > 0 && (
        <section aria-label="Merged today">
          <button type="button" className="dash-queue__fold" aria-expanded={showMerged} onClick={() => setShowMerged((held) => !held)}>
            Merged today <span>{merged.length}</span>
          </button>
          {showMerged && (
            <ul>
              {merged.map((row) => (
                <Row key={row.itemId} row={row} onOpen={open} />
              ))}
            </ul>
          )}
        </section>
      )}
      <p className="dash-queue__note">Order comes from dependency edges, then priority. Change it in the milestone view.</p>
    </div>
  );
}
