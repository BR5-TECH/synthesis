/**
 * The loaders of the Dashboard (`DSH-dashboard.md` DSH-FR-RNTX,
 * `PRL-project-line.md` PRL-FR-UVZK).
 *
 * Each part has a loader of its own, held by `useWidget`, so the rules of
 * DSH-FR-17, DSH-FR-18, and DSH-FR-19 apply to each part: no part waits for
 * another, a failed part shows its own error, and an overtaken result is
 * discarded. The Dashboard holds no timer: it re-invokes a loader when an event
 * of that loader arrives.
 */
import { useCallback, useEffect, useMemo } from "react";

import * as api from "../../api";
import * as events from "../../events";
import * as factoryEvents from "../../factoryEvents";
import { listenProject } from "../../projectEvents";
import { factoryErrorCode, factoryErrorMessage } from "../../state/factoryErrors";
import { loadFactoryPlan, type FactoryPlan } from "../../state/factoryPlan";
import type { DeliveryMilestones, DueReminder, FactorySettings, FactoryState, HldGaps, HldIndex, InboxItem, Spend, SpendScope, TaskCoverage } from "../../types";
import type { Topic } from "../../types/conversation";
import type { FactoryBrief } from "../../types/factoryBrief";
import { useWidget, type WidgetErrorText, type WidgetState } from "../dashboardWidget";

export const TOPICS_CHANGED = "conversation-topics-changed";

/** The text of a refused Factory loader. The log carries the code alone. */
export const FACTORY_ERROR_TEXT: WidgetErrorText = {
  describe: factoryErrorMessage,
  code: factoryErrorCode,
};

const loadMilestones = () => api.loadDeliveryMilestones(false);
const readMilestones = () => api.loadDeliveryMilestones(true);
const loadBrief = () => api.getFactoryBrief();

export type Part<T> = ReturnType<typeof useWidget<T>>;

export interface DashboardData {
  state: Part<FactoryState>;
  index: Part<HldIndex>;
  gaps: Part<HldGaps>;
  inbox: Part<InboxItem[]>;
  plan: Part<FactoryPlan | null>;
  /** PRL-FR-TVLZ: the components of the settings, in settings order. */
  settings: Part<FactorySettings>;
  /** TCC-FR-PNFF: the results of the task coverage checks. */
  coverage: Part<TaskCoverage[]>;
  /** PRL-FR-FZXI. */
  milestones: Part<DeliveryMilestones>;
  /** DSH-FR-BGUK, PRL-FR-HKVW. */
  brief: Part<FactoryBrief>;
  /** DSH-FR-YEAM. */
  reminders: Part<DueReminder[]>;
  refreshAll: () => void;
}

/** Subscribe to `listeners`, and unsubscribe each one once on cleanup. */
function useListeners(subscribe: () => Promise<() => void>[], deps: unknown[]) {
  useEffect(() => {
    const pending = subscribe();
    return () => {
      pending.forEach((p) => void p.then((un) => un()).catch(() => {}));
    };
    // The caller names the dependencies.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, deps);
}

/** DSH-FR-RNTX: the loaders of the Dashboard, with their refresh events. */
export function useDashboardData(): DashboardData {
  const state = useWidget<FactoryState>("factory_state", api.getFactoryState, FACTORY_ERROR_TEXT);
  const index = useWidget<HldIndex>("hld_index", api.loadHldIndex, FACTORY_ERROR_TEXT);
  const gaps = useWidget<HldGaps>("hld_gaps", api.loadHldGaps, FACTORY_ERROR_TEXT);
  const inbox = useWidget<InboxItem[]>("factory_inbox", api.listFactoryInbox, FACTORY_ERROR_TEXT);
  const plan = useWidget<FactoryPlan | null>("factory_plan", loadFactoryPlan, FACTORY_ERROR_TEXT);
  const settings = useWidget<FactorySettings>("factory_settings", api.getFactorySettings, FACTORY_ERROR_TEXT);
  const coverage = useWidget<TaskCoverage[]>("task_coverage", api.loadTaskCoverage, FACTORY_ERROR_TEXT);
  const milestones = useWidget<DeliveryMilestones>("delivery", loadMilestones, FACTORY_ERROR_TEXT);
  const brief = useWidget<FactoryBrief>("factory_brief", loadBrief, FACTORY_ERROR_TEXT);
  const reminders = useWidget<DueReminder[]>("due_reminders", api.listDueReminders, FACTORY_ERROR_TEXT);

  const { refresh: rState, refreshSoon: sState, reset: xState } = state;
  const { refresh: rIndex, refreshSoon: sIndex, reset: xIndex } = index;
  const { refresh: rGaps, refreshSoon: sGaps, reset: xGaps } = gaps;
  const { refresh: rInbox, refreshSoon: sInbox, reset: xInbox } = inbox;
  const { refresh: rPlan, refreshSoon: sPlan, reset: xPlan } = plan;
  const { refresh: rSettings, refreshSoon: sSettings, reset: xSettings } = settings;
  const { refresh: rCoverage, refreshSoon: sCoverage, reset: xCoverage } = coverage;
  const { refresh: rMilestones, refreshSoon: sMilestones, reset: xMilestones } = milestones;
  const { refresh: rBrief, refreshSoon: sBrief, reset: xBrief } = brief;
  const { refresh: rReminders, reset: xReminders } = reminders;

  const refreshAll = useCallback(() => {
    rState();
    rIndex();
    rGaps();
    rInbox();
    rPlan();
    rSettings();
    rCoverage();
    rMilestones();
    rBrief();
    rReminders();
  }, [rState, rIndex, rGaps, rInbox, rPlan, rSettings, rCoverage, rMilestones, rBrief, rReminders]);

  // DSH-FR-17: every loader is invoked at once and none is waited for.
  useEffect(() => refreshAll(), [refreshAll]);

  useListeners(
    () => [
      factoryEvents.onFactoryChanged(() => {
        sState();
        sGaps();
        sInbox();
        sBrief();
        // FOR-FR-MDXF: a change of the plan's Flow file changes the revision.
        sPlan();
        sMilestones();
        // TCC-FR-CAHA.
        sCoverage();
      }),
      factoryEvents.onHldIndexChanged(() => {
        sIndex();
        sGaps();
        // HLI-FR-LDDU: the event also follows a change of the HLD files of the settings.
        sSettings();
      }),
      factoryEvents.onFactoryInboxChanged(() => {
        sInbox();
        sBrief();
      }),
      factoryEvents.onFactoryBriefChanged(() => sBrief()),
      events.onProjectTreeChanged(() => {
        sPlan();
        sMilestones();
      }),
      listenProject(events.DELIVERY_SOURCE_CHANGED, () => refreshAll()),
      listenProject(events.GITHUB_DELIVERY_PLAN_CHANGED, () => {
        sPlan();
        sMilestones();
      }),
      // PRL-FR-UVZK: a finished poll of GitHub reads the source again.
      listenProject(events.GITHUB_POLLING_CHANGED, () => rMilestones(readMilestones)),
    ],
    [refreshAll, sState, sGaps, sInbox, sBrief, sPlan, sMilestones, sCoverage, sIndex, sSettings, rMilestones],
  );

  // DSH-FR-19: a change of the active worktree discards each outstanding
  // result, and reads again against the new root.
  useListeners(
    () => [
      events.onWorktreeContextChanged(() => {
        xState();
        xIndex();
        xGaps();
        xInbox();
        xPlan();
        xSettings();
        xCoverage();
        xMilestones();
        xBrief();
        xReminders();
        refreshAll();
      }),
    ],
    [refreshAll, xState, xIndex, xGaps, xInbox, xPlan, xSettings, xCoverage, xMilestones, xBrief, xReminders],
  );

  return { state, index, gaps, inbox, plan, settings, coverage, milestones, brief, reminders, refreshAll };
}

/** TPL-FR-UYFW: the open topics, read again on each change of them. */
export function useOpenTopics(): { topics: Topic[]; refresh: () => void } {
  const { state, refresh } = useWidget<Topic[]>("open_topics", api.listOpenTopics, FACTORY_ERROR_TEXT);
  useEffect(() => refresh(), [refresh]);
  useListeners(() => [listenProject(TOPICS_CHANGED, () => refresh())], [refresh]);
  const topics = useMemo(() => [...(state.data ?? [])].sort((a, b) => b.lastAt.localeCompare(a.lastAt)), [state.data]);
  return { topics, refresh: useCallback(() => refresh(), [refresh]) };
}

/** A scope as a stable key, so a loader changes only where the scope changes. */
const scopeKey = (scope: SpendScope) =>
  scope.kind === "project" ? "project" : scope.kind === "milestone" ? `m:${scope.itemId}` : `r:${scope.name}`;

/**
 * PRL-FR-WTPW / WQU-FR-PEJC: the spend of one scope, read again on a change of
 * the scope, on `"factory spend changed"`, and on `"factory changed"`.
 * PRL-FR-ASPK: `reload` reads it again after a saved limit.
 */
export function useSpend(
  scope: SpendScope | null,
): { state: WidgetState<Spend>; reload: () => void } {
  const key = scope ? scopeKey(scope) : null;
  const load = useCallback(
    () => (scope ? api.loadFactorySpend(scope) : Promise.reject("no_scope")),
    // The key names the scope.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [key],
  );
  const spend = useWidget<Spend>("factory_spend", load, FACTORY_ERROR_TEXT);
  const { refresh, reset } = spend;
  useEffect(() => {
    if (key === null) {
      reset();
      return;
    }
    refresh();
  }, [key, refresh, reset]);
  useListeners(
    () =>
      key === null
        ? []
        : [
            factoryEvents.onFactorySpendChanged(() => refresh()),
            factoryEvents.onFactoryChanged(() => refresh()),
          ],
    [key, refresh],
  );
  const reload = useCallback(() => {
    if (key !== null) refresh();
  }, [key, refresh]);
  return { state: spend.state, reload };
}
