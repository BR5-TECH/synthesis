/**
 * NAW-FR-CQDF: the feature tag of a draft's action row. A draft that is a
 * change request of a feature with no task yet names that feature, and the tag
 * opens the change request tab, where the author shapes the whole set and
 * creates the tasks.
 */
import { useMemo } from "react";

import * as api from "../../api";
import { loadFactoryPlan } from "../../state/factoryPlan";
import { openFeatureChangeRequests } from "../../state/factoryTabs";
import { useFactoryLoad } from "../Factory/useFactoryLoad";
import { unpublishedRowId } from "../Factory/tabs/craModel";

export function FeatureTag({ draftId }: { draftId: string }) {
  const state = useFactoryLoad("factory_state", api.getFactoryState, { enabled: true, events: ["factory"] });
  const set = useMemo(() => {
    const all = state.data?.unpublished ?? [];
    const own = all.find((u) => u.draftId === draftId);
    return own ? all.filter((u) => u.featureId === own.featureId) : [];
  }, [state.data, draftId]);
  // The plan names the feature. A draft with no feature reads no plan.
  const plan = useFactoryLoad("factory_plan", loadFactoryPlan, { enabled: set.length > 0 });
  if (set.length === 0) return null;
  const at = set.findIndex((u) => u.draftId === draftId);
  const { featureId, itemId } = set[at];
  const name = plan.data?.byId.get(featureId)?.name ?? featureId;
  const place = set.length > 1 ? ` · ${at + 1} of ${set.length}` : "";
  return (
    <button
      type="button"
      className="draft-workspace__graduation t-ui-xs"
      data-testid="draft-feature-tag"
      title="Open the change requests of the feature"
      onClick={() => openFeatureChangeRequests(featureId, itemId ?? unpublishedRowId(draftId))}
    >
      Change request of {name}
      {place}
    </button>
  );
}
