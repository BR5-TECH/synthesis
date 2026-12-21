/**
 * WQU-FR-BQRD: the lane of a feature that GitHub reports as done, shown while
 * the Delivered outside filter is on. It has no chip, no drag, no keyboard
 * move, no drop, no Start, and no approval. Its name opens the feature view.
 */
import type { FactoryRoute } from "../../state/factoryRoutes";
import type { QueueLane } from "./queueModel";

export function DeliveredLane({ lane, onRoute }: { lane: QueueLane; onRoute: (route: FactoryRoute) => void }) {
  return (
    <div
      role="group"
      className="fac-lane"
      data-testid={`queue-lane-${lane.itemId}`}
      data-kind="feature"
      data-delivered="true"
      aria-label={lane.name}
    >
      <span className="fac-lane__ids">{lane.hld.join(", ")}</span>
      <button
        type="button"
        className="fac-lane__name fac-lane__open"
        title="Open the feature"
        onClick={() => onRoute({ kind: "plan_feature", itemId: lane.itemId })}
      >
        {lane.name}
      </button>
      <span className="badge" data-testid={`queue-delivered-${lane.itemId}`}>
        delivered outside the Factory
      </span>
    </div>
  );
}
