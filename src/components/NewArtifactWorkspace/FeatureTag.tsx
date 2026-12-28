/**
 * NAW-FR-CQDF: the feature tag of a task's action row. A task that
 * belongs to a feature and is not in the plan yet names that feature, and the
 * tag opens the task tab, where the author shapes the whole set and adds it to
 * the plan.
 */
import { useMemo } from "react";

import * as api from "../../api";
import { loadFactoryPlan } from "../../state/factoryPlan";
import { openFeatureTasks } from "../../state/factoryTabs";
import { useFactoryLoad } from "../Factory/useFactoryLoad";
import { unpublishedRowId } from "../Factory/tabs/featureTasksModel";

export function FeatureTag({ taskId }: { taskId: string }) {
  const state = useFactoryLoad("factory_state", api.getFactoryState, { enabled: true, events: ["factory"] });
  const set = useMemo(() => {
    const all = state.data?.unpublished ?? [];
    const own = all.find((u) => u.taskId === taskId);
    return own ? all.filter((u) => u.featureId === own.featureId) : [];
  }, [state.data, taskId]);
  // The plan names the feature. A task with no feature reads no plan.
  const plan = useFactoryLoad("factory_plan", loadFactoryPlan, { enabled: set.length > 0 });
  if (set.length === 0) return null;
  const at = set.findIndex((u) => u.taskId === taskId);
  const { featureId, itemId } = set[at];
  const name = plan.data?.byId.get(featureId)?.name ?? featureId;
  const place = set.length > 1 ? ` · ${at + 1} of ${set.length}` : "";
  return (
    <button
      type="button"
      className="task-workspace__graduation t-ui-xs"
      data-testid="task-feature-tag"
      title="Open the tasks of the feature"
      onClick={() => openFeatureTasks(featureId, itemId ?? unpublishedRowId(taskId))}
    >
      Task of {name}
      {place}
    </button>
  );
}
