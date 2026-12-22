/**
 * The batch decision (`BTD-batch-decision.md`): the modal where the author
 * starts approved change requests. It shows known facts alone: the spend so
 * far against the limit, the concurrency, the pass budget, the agents and the
 * start of each change request, and the overlaps between them. Only its
 * primary action starts runs.
 */
import { useCallback, useEffect, useMemo, useState } from "react";

import * as api from "../../api";
import { logInfo, logWarn } from "../../logging";
import { closeBatchDecision, useBatchDecision, type BatchDecisionRequest } from "../../state/batchDecision";
import { factoryColumn } from "../../state/discussionColumn";
import { factoryErrorCode } from "../../state/factoryErrors";
import { loadFactoryPlan, milestoneOf } from "../../state/factoryPlan";
import { showFactoryDone, showFactoryRefusal } from "../../state/factoryToasts";
import type { FactoryDiscussionTarget, FactoryItem, Spend, SpendScope } from "../../types";
import { Modal } from "../DraftsPanelParts";
import { isMacPlatform } from "../../platform";
import { formatMoney, formatTokens } from "./factoryModel";
import {
  autonomyLine,
  batchTitle,
  freeSlots,
  holdList,
  limitLine,
  overlapKey,
  pausedLine,
  primaryLabel,
  refusalWords,
  startsCells,
  type HoldChoice,
} from "./tabs/btdModel";
import { FactoryFloorColumn } from "./floor/FactoryFloorColumn";
import { citation, itemName, overlapsAmong, profileOf, taskLabels, edgesAmong } from "./tabs/tabModel";
import { useCrTitles } from "./tabs/useCrTitles";
import { useFactoryLoad } from "./useFactoryLoad";

/** BTD-FR-YTRB / BTD-FR-ONVV: the spend cell. */
function spendCell(spend: Spend | null): { value: string; sub: string } {
  if (!spend) return { value: "not read", sub: "" };
  const tokens = spend.tokens.input + spend.tokens.output;
  const runs = `${spend.runs} ${spend.runs === 1 ? "run" : "runs"}`;
  const tokensOnly =
    spend.runsWithoutMoney > 0
      ? ` · ${spend.runsWithoutMoney} ${spend.runsWithoutMoney === 1 ? "run counts" : "runs count"} in tokens alone`
      : "";
  if (spend.money !== null) return { value: formatMoney(spend.money), sub: `${formatTokens(tokens)} · ${runs}${tokensOnly}` };
  return { value: formatTokens(tokens), sub: `${runs}${tokensOnly}` };
}

function limitCell(spend: Spend | null): string {
  const limit = spend?.limit ?? null;
  if (!limit) return "no limit";
  return [limit.money !== null ? formatMoney(limit.money) : null, limit.tokens !== null ? formatTokens(limit.tokens) : null]
    .filter((p): p is string => p !== null)
    .join(" · ");
}

function BatchDecisionModal({ request }: { request: BatchDecisionRequest }) {
  const state = useFactoryLoad("factory_state", api.getFactoryState, { enabled: true, events: ["factory"] });
  const plan = useFactoryLoad("factory_plan", loadFactoryPlan, { enabled: true, events: ["factory"] });
  // BTD-FR-PLJR / BTD-FR-ICUG: the facts are read again on each change of the Factory.
  const capacity = useFactoryLoad("graduation_capacity", api.getGraduationCapacity, { enabled: true, events: ["factory"] });
  const config = useFactoryLoad("project_config", api.loadProjectConfig, { enabled: true, events: ["factory"] });
  const integrations = useFactoryLoad("stage_integrations", api.getProjectAgenticStageIntegrations, { enabled: true });
  const revision = state.data?.planRevision ?? "";
  const loadOverlaps = useCallback(() => api.previewQueueChange([]), []);
  const preview = useFactoryLoad("batch_overlaps", loadOverlaps, { enabled: revision !== "", key: revision });

  const milestone = plan.data && request.itemIds[0] ? milestoneOf(plan.data, request.itemIds[0]) : null;
  const scope: SpendScope | null = milestone ? { kind: "milestone", itemId: milestone } : null;
  const loadSpend = useCallback(() => (scope ? api.loadFactorySpend(scope) : Promise.reject("no_scope")), [milestone]); // eslint-disable-line react-hooks/exhaustive-deps
  const spend = useFactoryLoad("batch_spend", loadSpend, { enabled: scope !== null, key: milestone ?? "", events: ["factory"] });

  const [choices, setChoices] = useState(new Map<string, HoldChoice>());
  const [refused, setRefused] = useState(new Map<string, string>());
  const [busy, setBusy] = useState(false);
  const [discussion, setDiscussion] = useState(false);

  // SNV-FR-56: the search overlay (SCH-FR-BMTH) opens in place of the modal, so at most one overlay shows.
  // The capture phase sees the key before the shell, which then opens the search.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const commandKey = isMacPlatform() ? e.metaKey : e.ctrlKey;
      if (commandKey && e.key.toLowerCase() === "k") closeBatchDecision();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);

  const rows = useMemo<FactoryItem[]>(() => {
    if (!state.data) return [];
    const wanted = new Set(request.itemIds);
    return state.data.order
      .filter((id) => wanted.has(id))
      .map((id) => state.data!.items.find((i) => i.itemId === id))
      .filter((i): i is FactoryItem => i !== undefined);
  }, [state.data, request.itemIds]);
  const ids = useMemo(() => rows.map((r) => r.itemId), [rows]);
  const labels = useMemo(() => (state.data ? taskLabels(state.data, plan.data) : new Map<string, string>()), [state.data, plan.data]);
  const label = (id: string) => labels.get(id) ?? id;
  const titles = useCrTitles(rows);
  // FOR-FR-VSBY: an ad-hoc item has the name that the author gave it.
  const titleOf = (id: string) => rows.find((r) => r.itemId === id && r.kind === "adhoc")?.name ?? titles.get(id) ?? itemName(plan.data, state.data, id);
  const overlaps = useMemo(
    () => overlapsAmong(preview.data?.overlaps ?? [], ids, edgesAmong(plan.data, ids), state.data?.order ?? []),
    [preview.data, ids, plan.data, state.data],
  );
  const hold = holdList(overlaps, choices);
  const held = new Set(hold.map((h) => h.itemId));
  const starts = startsCells(rows, held, freeSlots(capacity.data), label);
  const milestoneName = milestone ? plan.data?.byId.get(milestone)?.name ?? milestone : "project";
  const level =
    state.data?.autonomy.milestones.find((m) => m.itemId === milestone)?.level ?? state.data?.autonomy.project ?? "step";
  const paused = state.data?.paused ?? null;
  const reached = spend.data?.reached === true;
  const passBudget = config.data?.graduationPassBudget ?? 2;
  const limit = capacity.data?.limit ?? null;
  const spent = spendCell(spend.data);

  const start = async () => {
    if (busy || paused || reached || rows.length === 0) return;
    setBusy(true);
    try {
      const result = await api.startFactoryRuns(ids, hold);
      logInfo(["frontend"], "factory batch started", {
        started: result.started.length,
        held: result.held.length,
        refused: result.refused.length,
      });
      if (result.refused.length === 0) {
        showFactoryDone(`${result.started.length} ${result.started.length === 1 ? "run" : "runs"} started`);
        closeBatchDecision();
        return;
      }
      setRefused(new Map(result.refused.map((r) => [r.itemId, refusalWords(r.reason)])));
      if (result.started.length > 0) showFactoryDone(`${result.started.length} started, ${result.refused.length} refused`);
    } catch (e) {
      logWarn(["frontend"], "factory batch start refused", { code: factoryErrorCode(e), count: ids.length });
      showFactoryRefusal("Runs not started", e);
    } finally {
      setBusy(false);
    }
  };

  const discussionTarget: FactoryDiscussionTarget = { kind: "factory", surface: "batch", subject: milestone };
  const blocked = Boolean(paused) || reached || rows.length === 0;
  return (
    <Modal label={batchTitle(rows.length, rows[0] ? titleOf(rows[0].itemId) : null)} onClose={closeBatchDecision} className={`modal--wide fac-btd${discussion ? " fac-btd--discussion" : ""}`}>
      <div className="fac-btd__frame" data-testid="batch-decision">
        <div className="fac-btd__main">
          <div className="modal__head">
            <h2 className="modal__title">{batchTitle(rows.length, rows[0] ? titleOf(rows[0].itemId) : null)}</h2>
            <button
              type="button"
              className="btn btn--ghost btn--sm"
              aria-pressed={discussion}
              aria-label={discussion ? "Hide the discussion" : "Show the discussion"}
              data-testid="btd-discussion-toggle"
              onClick={() => setDiscussion((d) => !d)}
            >
              Discussion
            </button>
          </div>
          <div className="modal__body fac-btd__body">
            <p className="fac-btd__autonomy" data-testid="btd-autonomy">{autonomyLine(level, rows.length)}</p>
            <div className="fac-btd__facts">
              <div className="dash-widget fac-btd__fact" data-testid="btd-spend">
                <span className="t-eyebrow">Spent · {milestoneName}</span>
                <span className="fac-btd__value">{spent.value}</span>
                <span className="fac-btd__sub">{spent.sub}</span>
              </div>
              <div className="dash-widget fac-btd__fact" data-testid="btd-limit">
                <span className="t-eyebrow">Limit · {milestoneName}</span>
                <span className="fac-btd__value">{limitCell(spend.data)}</span>
                <span className="fac-btd__sub">new runs pause at it</span>
              </div>
              <div className="dash-widget fac-btd__fact" data-testid="btd-concurrency">
                <span className="t-eyebrow">Concurrency</span>
                <span className="fac-btd__value">{limit === null ? "not read" : limit === "unlimited" ? "unlimited" : `${limit} parallel`}</span>
                <span className="fac-btd__sub">{capacity.data ? `${capacity.data.inUse} slots in use` : ""}</span>
              </div>
              <div className="dash-widget fac-btd__fact" data-testid="btd-pass-budget">
                <span className="t-eyebrow">Pass budget</span>
                <span className="fac-btd__value">{passBudget} each</span>
                <span className="fac-btd__sub">then it asks you</span>
              </div>
            </div>
            <table className="fac-btd__table" data-testid="btd-table">
              <thead>
                <tr>
                  <th scope="col">Change request</th>
                  <th scope="col">Implementation</th>
                  <th scope="col">Review</th>
                  <th scope="col">Starts</th>
                  <th scope="col">Areas</th>
                </tr>
              </thead>
              <tbody>
                {rows.map((item) => (
                  <tr key={item.itemId} data-testid={`btd-row-${item.itemId}`}>
                    <td>
                      <span className="fac-btd__cite">{citation(item, label(item.itemId))}</span>
                      <span className="fac-btd__title">{titleOf(item.itemId)}</span>
                      {refused.has(item.itemId) && (
                        <span className="fac-btd__refused" role="alert">
                          {refused.get(item.itemId)}
                        </span>
                      )}
                    </td>
                    <td>{profileOf(item, "implementation", integrations.data).words}</td>
                    <td>{profileOf(item, "review", integrations.data).words}</td>
                    <td>
                      <span className={starts.get(item.itemId) === "now" ? "" : "badge badge--warn"}>{starts.get(item.itemId)}</span>
                    </td>
                    <td className="fac-btd__areas">{(plan.data?.byId.get(item.itemId)?.footprint ?? []).join(", ")}</td>
                  </tr>
                ))}
              </tbody>
            </table>
            {overlaps.length > 0 && (
              <div className="fac-btd__overlaps" role="group" aria-label="Overlaps">
                <p className="fac-btd__overlap-head">
                  {overlaps.length} {overlaps.length === 1 ? "overlap" : "overlaps"}.
                </p>
                {overlaps.map((o) => {
                  const key = overlapKey(o);
                  const choice = choices.get(key) ?? "hold";
                  const pick = (next: HoldChoice) => setChoices((m) => new Map(m).set(key, next));
                  return (
                    <div key={key} className="fac-btd__overlap" data-testid={`btd-overlap-${key}`}>
                      <p className="fac-btd__overlap-line">
                        {label(o.a)} and {label(o.b)} have no edge, but both change {o.paths.join(", ")}.
                      </p>
                      <label className="fac-btd__choice">
                        <input type="radio" name={key} checked={choice === "hold"} onChange={() => pick("hold")} />
                        Hold {label(o.b)} until {label(o.a)} merges
                      </label>
                      <label className="fac-btd__choice">
                        <input type="radio" name={key} checked={choice === "run"} onChange={() => pick("run")} />
                        Run both, resolve in the pull requests
                      </label>
                    </div>
                  );
                })}
              </div>
            )}
            {paused && (
              <p className="fac-btd__stop" role="status" data-testid="btd-paused">
                {pausedLine(paused)}
              </p>
            )}
            {reached && spend.data && (
              <p className="fac-btd__stop" role="status" data-testid="btd-limit-reached">
                {limitLine(spend.data, milestoneName)}
              </p>
            )}
          </div>
          <div className="modal__actions fac-btd__actions">
            <p className="fac-btd__foot">Spend is reported after each turn.</p>
            <button type="button" className="btn" onClick={closeBatchDecision}>
              Cancel
            </button>
            <button
              type="button"
              className="btn btn--primary"
              disabled={busy || blocked}
              onClick={() => void start()}
              data-testid="btd-start"
            >
              {primaryLabel(rows.length, held.size)}
            </button>
          </div>
        </div>
        {discussion && (
          <FactoryFloorColumn
            target={discussionTarget}
            column={factoryColumn(`batch:${milestone ?? "project"}`)}
            selection={milestone ? { itemId: milestone } : {}}
            fallbackSees={[
              { kind: "batch", label: `batch ${rows.length} CRs`, ref: null },
              { kind: "spend", label: `${milestoneName} spend so far`, ref: null },
              ...overlaps.map((o) => ({ kind: "overlap", label: `overlap ${label(o.a)}, ${label(o.b)}`, ref: null })),
              { kind: "limits", label: "run limits", ref: null },
              { kind: "isolation", label: "no source code", ref: null },
            ]}
            hidden={false}
            focusSignal={0}
            noun="batch"
            ownerLabel="Batch"
            subject="this batch"
            testId="btd-discussion"
          />
        )}
      </div>
    </Modal>
  );
}

/** BTD-FR-ZBAB / BTD-FR-GKYS: the modal of the open request, mounted only while open. */
export function BatchDecisionHost() {
  const request = useBatchDecision();
  if (!request) return null;
  return <BatchDecisionModal key={request.id} request={request} />;
}
