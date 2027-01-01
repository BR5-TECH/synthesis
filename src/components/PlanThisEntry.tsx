/**
 * The entry **Plan this with @<agent>** of the menu of a note and of a task
 * (`NTS-notes.md` NTS-FR-CERX, `DRP-tasks-panel.md` DRP-FR-DFGI). It reads the
 * planning agent, the delivery source, and the tasks when its menu
 * opens, so a closed menu costs nothing.
 */
import type { ReactElement } from "react";

import * as api from "../api";
import { useProjectAgents } from "../state/agentRegistry";
import { planThis, type PlanSource } from "../state/planThis";
import { nicknameOf } from "./Editor/hld/useHldProject";
import { useFactoryLoad } from "./Factory/useFactoryLoad";

export function PlanThisEntry({
  source,
  refusal,
  onDone,
  children,
}: {
  source: PlanSource;
  /** Why this subject cannot be planned, or null. */
  refusal: string | null;
  onDone: () => void;
  /** The entry in the look of its menu. `reason` is set where the entry is disabled. */
  children: (label: string, reason: string | undefined, run: () => void) => ReactElement;
}) {
  const agents = useProjectAgents();
  const delivery = useFactoryLoad("delivery_source", api.getDeliverySource, { enabled: true });
  const state = useFactoryLoad("factory_state", api.getFactoryState, { enabled: true, events: ["factory"] });
  const planner = nicknameOf(agents, state.data?.roles.planning ?? null) ?? "planner";
  const planned =
    source.kind === "task" && (state.data?.unpublished ?? []).some((u) => u.taskId === source.taskId);
  const reason =
    refusal ??
    (planned ? "This task belongs to a feature already" : null) ??
    (delivery.data?.kind === "none" ? "The project has no delivery source" : null) ??
    // The plan is not read yet, or the read failed.
    (delivery.data ? null : (delivery.error ?? "Reading the delivery source…"));
  return children(`Plan this with @${planner}`, reason ?? undefined, () => {
    onDone();
    void planThis(source);
  });
}
