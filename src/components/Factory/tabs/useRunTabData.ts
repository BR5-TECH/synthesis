/**
 * The reads of the run tab (`FRT-factory-run-tab.md` FRT-FR-VPNQ, FRT-FR-MZIA,
 * FRT-FR-RQTO): the Factory state and the plan, the runs of the project and
 * the capacity, read again on `"factory changed"`, `"graduation queue
 * changed"`, and `"graduation run changed"`, and the spend of the milestone
 * and of its release.
 */
import { useCallback, useEffect, useRef, useState } from "react";

import * as api from "../../../api";
import { onGraduationQueueChanged, onGraduationRunChanged } from "../../../events";
import { onFactoryChanged } from "../../../factoryEvents";
import { logWarn } from "../../../logging";
import { forgetRunsExcept } from "../../../state/escalationDrafts";
import { loadFactoryPlan, milestoneOf, type FactoryPlan } from "../../../state/factoryPlan";
import { coalesce, readableCapacity } from "../../../state/graduation";
import type { FactoryState, GraduationCapacity, GraduationRun, IsolationState, ProjectAgenticStageIntegrations, Spend, SpendScope } from "../../../types";
import { useFactoryLoad, type FactoryLoad } from "../useFactoryLoad";

export interface RunTabData {
  state: FactoryLoad<FactoryState>;
  plan: FactoryLoad<FactoryPlan | null>;
  runs: Map<string, GraduationRun>;
  runsError: string | null;
  capacity: GraduationCapacity | null;
  isolation: IsolationState | null;
  /** FRT-FR-XAWL: the project defaults of the review profile. */
  integrations: ProjectAgenticStageIntegrations | null;
  /** FRT-FR-HQHM: the scope whose spend reached its limit, milestone first, and its spend. */
  gate: { scope: SpendScope; name: string; spend: Spend } | null;
  /** The milestone scope and its spend, for the banner after a raise. */
  milestoneSpend: { scope: SpendScope; name: string; spend: Spend | null } | null;
  reloadRuns: () => Promise<void>;
  reloadSpend: () => void;
}

export function useRunTabData(runId: string): RunTabData {
  const state = useFactoryLoad("factory_state", api.getFactoryState, { enabled: true, events: ["factory"] });
  const itemId = state.data?.items.find((i) => i.runs.includes(runId))?.itemId ?? null;
  const plan = useFactoryLoad("factory_plan", loadFactoryPlan, { enabled: true, events: ["factory"] });
  const isolation = useFactoryLoad("isolation_settings", api.loadIsolationSettings, { enabled: true });
  const integrations = useFactoryLoad("stage_integrations", api.getProjectAgenticStageIntegrations, { enabled: true });
  const [runs, setRuns] = useState(new Map<string, GraduationRun>());
  const [runsError, setRunsError] = useState<string | null>(null);
  const [capacity, setCapacity] = useState<GraduationCapacity | null>(null);
  const seq = useRef(0);

  const reloadRuns = useCallback(async () => {
    const mine = ++seq.current;
    const capacityRead = Promise.resolve()
      .then(() => api.getGraduationCapacity())
      .then(readableCapacity)
      .catch(() => null);
    try {
      const queue = await api.listGraduationQueue();
      if (mine !== seq.current) return;
      setRuns(new Map(queue.runs.map((r) => [r.id, r])));
      forgetRunsExcept(queue.runs.map((r) => r.id));
      setRunsError(null);
    } catch {
      if (mine !== seq.current) return;
      logWarn(["frontend"], "run tab could not read the runs", {});
      setRunsError("The runs could not be read.");
    }
    const read = await capacityRead;
    if (mine === seq.current) setCapacity(read);
  }, []);

  useEffect(() => {
    void reloadRuns();
    const coalesced = coalesce(() => void reloadRuns());
    const pending = [
      onGraduationQueueChanged(coalesced.ask),
      onGraduationRunChanged(coalesced.ask),
      onFactoryChanged(() => coalesced.ask()),
    ];
    return () => {
      coalesced.cancel();
      seq.current += 1;
      pending.forEach((p) => void p.then((off) => off()).catch(() => {}));
    };
  }, [reloadRuns]);

  const milestone = plan.data && itemId ? milestoneOf(plan.data, itemId) : null;
  const release = milestone ? plan.data?.byId.get(milestone)?.release ?? null : null;
  const loadMilestone = useCallback(
    () => (milestone ? api.loadFactorySpend({ kind: "milestone", itemId: milestone }) : Promise.reject("no_scope")),
    [milestone],
  );
  const loadRelease = useCallback(
    () => (release ? api.loadFactorySpend({ kind: "release", name: release }) : Promise.reject("no_scope")),
    [release],
  );
  // FRT-FR-RQTO: on open and on each change of the Factory.
  const mSpend = useFactoryLoad("run_tab_spend", loadMilestone, { enabled: milestone !== null, key: milestone ?? "", events: ["factory"] });
  const rSpend = useFactoryLoad("run_tab_release_spend", loadRelease, { enabled: release !== null, key: release ?? "", events: ["factory"] });
  const reloadSpend = useCallback(() => {
    mSpend.refresh();
    rSpend.refresh();
  }, [mSpend, rSpend]);

  const milestoneName = milestone ? plan.data?.byId.get(milestone)?.name ?? milestone : "";
  const milestoneScope: SpendScope | null = milestone ? { kind: "milestone", itemId: milestone } : null;
  const gate =
    milestoneScope && mSpend.data?.reached
      ? { scope: milestoneScope, name: milestoneName, spend: mSpend.data }
      : release && rSpend.data?.reached
        ? { scope: { kind: "release" as const, name: release }, name: `release ${release}`, spend: rSpend.data }
        : null;

  return {
    state,
    plan,
    runs,
    runsError,
    capacity,
    isolation: isolation.data,
    integrations: integrations.data,
    gate,
    milestoneSpend: milestoneScope ? { scope: milestoneScope, name: milestoneName, spend: mSpend.data } : null,
    reloadRuns,
    reloadSpend,
  };
}
