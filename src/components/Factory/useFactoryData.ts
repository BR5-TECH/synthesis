/**
 * The loaders of the Factory region (`FRG-factory-region.md` FRG-FR-OPQM).
 *
 * Each part of the region has a loader of its own, held by `useWidget`, so the
 * rules of DSH-FR-17, DSH-FR-18, and DSH-FR-19 apply to each part as to one
 * widget: no part waits for another, a failed part shows its own error, and an
 * overtaken result is discarded. The region holds no timer: it re-invokes a
 * loader when an event of that loader arrives.
 */
import { useCallback, useEffect } from "react";

import * as api from "../../api";
import * as events from "../../events";
import * as factoryEvents from "../../factoryEvents";
import { listenProject } from "../../projectEvents";
import { factoryErrorCode, factoryErrorMessage } from "../../state/factoryErrors";
import { loadFactoryPlan, type FactoryPlan } from "../../state/factoryPlan";
import type { FactorySettings, FactoryState, HldGaps, HldIndex, InboxItem, Spend, SpendScope, TaskCoverage } from "../../types";
import type { ReconcileFinding } from "../../types/reconcile";
import { useWidget, type WidgetErrorText, type WidgetState } from "../dashboardWidget";

/** The text of a refused Factory loader. The log carries the code alone. */
export const FACTORY_ERROR_TEXT: WidgetErrorText = {
  describe: factoryErrorMessage,
  code: factoryErrorCode,
};

const loadFindings = () => api.listReconcileFindings().then((answer) => answer.findings);

type Part<T> = ReturnType<typeof useWidget<T>>;

export interface FactoryData {
  state: Part<FactoryState>;
  index: Part<HldIndex>;
  gaps: Part<HldGaps>;
  inbox: Part<InboxItem[]>;
  plan: Part<FactoryPlan | null>;
  /** FRG-FR-TVLZ: the components of the settings, in settings order. */
  settings: Part<FactorySettings>;
  /** FRG-FR-SHHG: the Reconcile findings, for `N to reconcile`. */
  findings: Part<ReconcileFinding[]>;
  /** TCC-FR-PNFF: the results of the task coverage checks. */
  coverage: Part<TaskCoverage[]>;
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

/** FRG-FR-OPQM: the loaders of the region, with their refresh events. */
export function useFactoryData(): FactoryData {
  const state = useWidget<FactoryState>("factory_state", api.getFactoryState, FACTORY_ERROR_TEXT);
  const index = useWidget<HldIndex>("hld_index", api.loadHldIndex, FACTORY_ERROR_TEXT);
  const gaps = useWidget<HldGaps>("hld_gaps", api.loadHldGaps, FACTORY_ERROR_TEXT);
  const inbox = useWidget<InboxItem[]>("factory_inbox", api.listFactoryInbox, FACTORY_ERROR_TEXT);
  const plan = useWidget<FactoryPlan | null>("factory_plan", loadFactoryPlan, FACTORY_ERROR_TEXT);
  const settings = useWidget<FactorySettings>("factory_settings", api.getFactorySettings, FACTORY_ERROR_TEXT);
  const findings = useWidget<ReconcileFinding[]>("reconcile_findings", loadFindings, FACTORY_ERROR_TEXT);
  const coverage = useWidget<TaskCoverage[]>("task_coverage", api.loadTaskCoverage, FACTORY_ERROR_TEXT);

  const { refresh: rState, reset: xState } = state;
  const { refresh: rIndex, reset: xIndex } = index;
  const { refresh: rGaps, reset: xGaps } = gaps;
  const { refresh: rInbox, reset: xInbox } = inbox;
  const { refresh: rPlan, reset: xPlan } = plan;
  const { refresh: rSettings, reset: xSettings } = settings;
  const { refresh: rFindings, reset: xFindings } = findings;
  const { refresh: rCoverage, reset: xCoverage } = coverage;

  const all = useCallback(() => {
    rState();
    rIndex();
    rGaps();
    rInbox();
    rPlan();
    rSettings();
    rFindings();
    rCoverage();
  }, [rState, rIndex, rGaps, rInbox, rPlan, rSettings, rFindings, rCoverage]);

  // DSH-FR-17: every loader is invoked at once and none is waited for.
  useEffect(() => all(), [all]);

  // FRG-FR-OPQM / INB-FR-KSJG / WQU-FR-LGEC.
  useListeners(
    () => [
      factoryEvents.onFactoryChanged(() => {
        rState();
        rGaps();
        rInbox();
        // FOR-FR-MDXF: a change of the plan's Flow file changes the revision.
        rPlan();
        // TCC-FR-CAHA.
        rCoverage();
      }),
      factoryEvents.onHldIndexChanged(() => {
        rIndex();
        rGaps();
        // HLI-FR-LDDU: the event also follows a change of the HLD files of the settings.
        rSettings();
      }),
      factoryEvents.onFactoryInboxChanged(() => rInbox()),
      // FRG-FR-SHHG: `N to reconcile` follows the findings.
      factoryEvents.onReconcileFindingsChanged(() => rFindings()),
      listenProject(events.DELIVERY_SOURCE_CHANGED, () => all()),
      listenProject(events.GITHUB_DELIVERY_PLAN_CHANGED, () => rPlan()),
    ],
    [all, rState, rIndex, rGaps, rInbox, rPlan, rSettings, rFindings, rCoverage],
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
        xFindings();
        xCoverage();
        all();
      }),
    ],
    [all, xState, xIndex, xGaps, xInbox, xPlan, xSettings, xFindings, xCoverage],
  );

  return { state, index, gaps, inbox, plan, settings, findings, coverage };
}

/** A scope as a stable key, so a loader changes only where the scope changes. */
const scopeKey = (scope: SpendScope) =>
  scope.kind === "project" ? "project" : scope.kind === "milestone" ? `m:${scope.itemId}` : `r:${scope.name}`;

/**
 * FRG-FR-DZQO / WQU-FR-PEJC: the spend of one scope, read again on a change of
 * the scope, on `"factory spend changed"`, and on `"factory changed"`.
 * FRG-FR-ASPK: `reload` reads it again after a saved limit.
 */
export function useSpend(
  widget: "factory_spend" | "queue_spend",
  scope: SpendScope | null,
): { state: WidgetState<Spend>; reload: () => void } {
  const key = scope ? scopeKey(scope) : null;
  const load = useCallback(
    () => (scope ? api.loadFactorySpend(scope) : Promise.reject("no_scope")),
    // The key names the scope.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [key],
  );
  const spend = useWidget<Spend>(widget, load, FACTORY_ERROR_TEXT);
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
