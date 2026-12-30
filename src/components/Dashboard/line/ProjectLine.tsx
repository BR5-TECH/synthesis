/**
 * The project line on top of the Dashboard (`PRL-project-line.md`): the goal,
 * the way from the HLD through the milestones to the last release with one mark
 * for each task, and the menu with the controls of the whole Factory.
 *
 * The line decides nothing about the work. It opens things, and each entry of
 * its menu is one operation of the core.
 */
import { useEffect, useMemo, useRef, useState } from "react";

import * as api from "../../../api";
import { logInfo, logWarn } from "../../../logging";
import type { DashboardViewControls } from "../../../state/dashboardView";
import { sameThing } from "../../../state/dashboardView";
import { factoryErrorCode } from "../../../state/factoryErrors";
import { recordHldRequest } from "../../../state/factoryTabs";
import { showFactoryRefusal } from "../../../state/factoryToasts";
import type { FactoryLevel, FactoryPauseReason, FactoryState } from "../../../types";
import { formatRelative } from "../../ProjectPicker";
import type { DecisionContext } from "../../../types/conversation";
import type { DashboardData } from "../useDashboardData";
import { useSpend } from "../useDashboardData";
import { GoalLine } from "./GoalLine";
import { LineMenu } from "./LineMenu";
import { LineTrack, type LineTarget } from "./LineTrack";
import { projectLine, unnamedRequests } from "./projectLineModel";
import { useTaskNames } from "../../Factory/tabs/useTaskTitles";
import { SpendDialog } from "./SpendDialog";

/** DCC-FR-LLJC: a card asked for the dialog of the limit, once for each number, and where the author decides. */
export interface LimitAsked {
  n: number;
  at?: DecisionContext;
}

/** PRL-FR-SYJN: who paused new runs, in words. */
export function pausedWords(reason: FactoryPauseReason, agent: string): string {
  switch (reason) {
    case "author":
      return "New runs are paused by you";
    case "agent":
      return `New runs are paused by ${agent}`;
    case "cost_gate":
      return "New runs are paused by the limit";
    case "failure":
      return "New runs are paused by a failed run";
  }
}

export function ProjectLine({
  data,
  view,
  full,
  agent,
  waiting,
  limitAsked,
  onClear,
  onOpenMap,
  onReconcile,
  onDrift,
  onSettings,
}: {
  data: DashboardData;
  view: DashboardViewControls;
  /** PRL-FR-YOOZ: the page is at rest and the side is closed. */
  full: boolean;
  /** The nickname of the default agent. */
  agent: string;
  /** The count of what waits for the author, for the menu. */
  waiting: number;
  limitAsked: LimitAsked;
  /** DSH-FR-EIUY: absent while nothing stands below the cut. */
  onClear?: () => void;
  onOpenMap: () => void;
  onReconcile: () => void;
  onDrift: () => void;
  onSettings?: () => void;
}) {
  const state = data.state.state.data;
  const plan = data.plan.state.data;
  const milestones = data.milestones.state.data;
  const taskNames = useTaskNames(unnamedRequests(state));
  const model = useMemo(
    () =>
      projectLine({
        milestones,
        plan,
        state,
        index: data.index.state.data,
        gaps: data.gaps.state.data,
        coverage: data.coverage.state.data,
        component: view.component,
        taskNames,
      }),
    [milestones, plan, state, data.index.state.data, data.gaps.state.data, data.coverage.state.data, view.component, taskNames],
  );
  const current = milestones?.milestones.find((m) => m.current) ?? null;
  const spend = useSpend(current ? { kind: "milestone", itemId: current.itemId } : null);
  const [spending, setSpending] = useState<LimitAsked | null>(null);
  const foot = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (limitAsked.n > 0) setSpending(limitAsked);
  }, [limitAsked]);

  /** PRL-FR-ZPKP: one operation of the menu, with its record and its refusal. */
  const run = async (name: string, act: () => Promise<FactoryState>, refusal: string, fields: Record<string, string> = {}) => {
    try {
      const next = await act();
      logInfo(["frontend"], name, { outcome: "done", ...fields });
      data.state.refresh(() => Promise.resolve(next));
    } catch (e) {
      logWarn(["frontend"], name, { outcome: factoryErrorCode(e), ...fields });
      showFactoryRefusal(refusal, e);
    }
  };
  const setLevel = (level: FactoryLevel) =>
    void run("factory autonomy set", () => api.setFactoryAutonomy({ kind: "project" }, level), "How work starts was not changed", {
      scope: "project",
      level,
    });

  const open = (target: LineTarget) => {
    if (target.kind === "hld") {
      // HLE-FR-ESMW: the gap filter belongs to the outline of the Editor tab.
      const document = { kind: "document", path: target.path } as const;
      if (!target.gaps && sameThing(view.side, document)) return view.closeSide();
      if (target.gaps) recordHldRequest(target.path, { gapFilter: true });
      view.openSide(document);
    } else if (sameThing(view.side, target.thing)) view.closeSide();
    else view.openSide(target.thing);
  };

  const brief = data.brief.state.data;
  const names = useMemo(() => new Map((plan?.items ?? []).map((item) => [item.id, item.name])), [plan]);
  const choices = useMemo(
    () => (plan?.items ?? []).filter((i) => i.kind === "milestone" || i.kind === "feature").map(({ id, name }) => ({ id, name })),
    [plan],
  );
  const failed = data.state.state.error ?? data.index.state.error;
  const loading = data.index.state.loading && data.milestones.state.loading;
  const paused = state?.paused ?? null;

  return (
    <header className="dash-line" data-full={full} data-testid="project-line">
      {full && !model.empty && (
        <div className="dash-line__goal">
          <GoalLine
            focus={brief?.focus ?? null}
            choices={choices}
            label={(id) => names.get(id) ?? id}
            onSaved={(next) => data.brief.refresh(() => Promise.resolve(next))}
          />
        </div>
      )}
      <div className="dash-line__row">
        <div className="dash-line__lead">
          {view.component !== null && (
            <span className="dash-line__component" title={`Only ${view.component} is shown`}>
              {view.component}
            </span>
          )}
        </div>
        {loading ? (
          <p className="dash-line__note">Reading the plan…</p>
        ) : (
          <LineTrack
            model={model}
            full={full}
            room={Boolean(onClear)}
            agent={agent}
            readAt={milestones?.stale && milestones.readAt ? formatRelative(milestones.readAt) : null}
            shown={view.side}
            onOpen={open}
          />
        )}
        <div className="dash-line__acts" ref={foot}>
          {(plan?.items.length ?? 0) > 0 && (
            // PRL-FR-QDLA: the queue opens on demand alone.
            <button
              type="button"
              className="btn btn--ghost btn--sm"
              data-testid="line-queue"
              aria-pressed={view.side?.kind === "queue"}
              onClick={() => open({ kind: "side", thing: { kind: "queue" } })}
            >
              Queue
            </button>
          )}
          {onClear && (
            <button type="button" className="btn btn--ghost btn--sm" data-testid="clear-view" onClick={onClear}>
              Clear view
            </button>
          )}
          <LineMenu
            level={state?.autonomy.project ?? null}
            paused={paused !== null}
            components={data.settings.state.data?.components ?? []}
            component={view.component}
            waiting={waiting}
            onLevel={setLevel}
            onPause={() => void run("new runs paused", () => api.pauseFactory("author"), "New runs were not paused")}
            onResume={() => void run("new runs resumed", api.resumeFactory, "New runs were not resumed")}
            onSpend={() => setSpending({ n: 0 })}
            onComponent={view.selectComponent}
            onWaits={() => view.openSide({ kind: "waits" })}
            onOpenMap={onOpenMap}
            onReconcile={onReconcile}
            onDrift={onDrift}
            onSettings={onSettings}
          />
        </div>
      </div>
      {failed && (
        // DSH-FR-18: the line keeps what it shows, and says what it could not read.
        <p className="dash-line__note" role="alert">
          The state of the project could not be read. {failed}{" "}
          <button type="button" className="dash-link" onClick={data.refreshAll}>
            Try again
          </button>
        </p>
      )}
      {paused && (
        <p className="dash-line__note" data-tone="warn" role="status" data-testid="paused-note">
          {pausedWords(paused.reason, agent)}.{" "}
          <button
            type="button"
            className="dash-link"
            onClick={() => void run("new runs resumed", api.resumeFactory, "New runs were not resumed")}
          >
            Resume
          </button>
        </p>
      )}
      {spend.state.data?.reached && (
        <p className="dash-line__note" data-tone="danger" role="status">
          The limit is reached.{" "}
          <button type="button" className="dash-link" onClick={() => setSpending({ n: 0 })}>
            Spend and limit
          </button>
        </p>
      )}
      {spending && (
        <SpendDialog
          milestone={current ? { itemId: current.itemId, name: current.name, release: current.release ?? null } : null}
          decidedAt={spending.at}
          onClose={() => setSpending(null)}
          onSaved={spend.reload}
          returnFocus={foot.current?.querySelector<HTMLElement>("[data-testid=line-menu]") ?? null}
        />
      )}
    </header>
  );
}
