/**
 * The run tab (`FRT-factory-run-tab.md`): the runs of one milestone beside the
 * selected run. The main column wraps the run region of the Runs panel
 * (`../../GraduationRuns/region.tsx`), so a run reads and is answered here as
 * it is there, and adds the Factory context around it: the header with Pause,
 * Restart and Discard, the Merge box of the pass strip, the failure view or the
 * live output,
 * and the cost gate. The docked Factory discussion of the surface `run`, or
 * `failure`, stands at the trailing side.
 */
import { useEffect, useMemo, useRef, useState } from "react";

import * as api from "../../../api";
import { logDebug, logInfo, logWarn } from "../../../logging";
import { useProjectAgents } from "../../../state/agentRegistry";
import { factoryColumn, factoryKindColumn } from "../../../state/discussionColumn";
import { factoryErrorCode } from "../../../state/factoryErrors";
import { takeTabView, useTabViewVersion } from "../../../state/factoryTabRequests";
import {
  factoryTabId,
  openChangeRequestTab,
  openFactoryTab,
  openHldFile,
  relabelFactoryTab,
  runEntryRequestId,
} from "../../../state/factoryTabs";
import { showFactoryDone, showFactoryRefusal } from "../../../state/factoryToasts";
import {
  canPause,
  graduationErrorMessage,
  removalStatement,
  runsRemovedByDiscard,
  stageDescriptorsFor,
} from "../../../state/graduation";
import { stagesWithLogAccess } from "../../../state/graduation/logScopes";
import { entryElement } from "../../../state/graduation/runEntries";
import { announceModalOpening } from "../../../state/modalOpening";
import { refusalString } from "../../../state/openspec/failureNotice";
import type { FactoryDiscussionTarget, FactoryTabTarget, GraduationRun } from "../../../types";
import { Splitter, useDiscussionSplit } from "../../DraftDiscussion";
import { SplitControls } from "../../DraftDiscussion/SplitControls";
import { gridTemplate } from "../../DraftDiscussion/ratio";
import { nicknameOf } from "../../Editor/hld/useHldEditor";
import { GraduationLogWindow } from "../../GraduationLogWindow";
import type { PressedAction, RunAct } from "../../GraduationRuns/actionRow";
import { bringIntoView } from "../../GraduationRuns/bringIntoView";
import { RunRegion } from "../../GraduationRuns/region";
import { refusalWords } from "./btdModel";
import { CostGate } from "./CostGate";
import { FactoryFloorColumn } from "../floor/FactoryFloorColumn";
import { budgetSpent, failureHeadline, railRows, showsFailure, tabLabel, waitersOf, waitingRows } from "./frtModel";
import { namedOptions, newestAgentMessage, openQuestion, putOption } from "./optionTransfer";
import { RunRail } from "./RunRail";
import { MaintainerActions } from "./MaintainerActions";
import { FailureView, LiveOutput } from "./RunParts";
import { citation, isAdhoc, itemName, profileOf, taskLabels } from "./tabModel";
import { useRunTabData } from "./useRunTabData";
import { isDoneState } from "../../../types/graduation";
import { holdsOpenPullRequest } from "../../../state/graduation/assist";

type RunTarget = Extract<FactoryTabTarget, { kind: "run" }>;

/** FRT-FR-ZYLZ. */
export const CONTINUE_LINE = "The run continues from its checkpoint. Your answer is saved in the run record.";

/**
 * INB-FR-XMNU: the foot bar of the run region is sticky and can be taller than
 * the scroll padding where its actions wrap. A row that ends under it is
 * scrolled up by the part that the foot covers.
 */
function clearOfFoot(node: HTMLElement): void {
  const scroller = node.closest<HTMLElement>(".fac-run__scroll");
  const foot = scroller?.querySelector<HTMLElement>(".graduation__foot");
  if (!scroller || !foot) return;
  const covered = node.getBoundingClientRect().bottom - foot.getBoundingClientRect().top;
  if (covered > 0) scroller.scrollTop += covered + 8;
}

/** FOR-FR-EMCT: the statuses of a task that takes a restart. */
const RESTARTABLE: ReadonlySet<string> = new Set(["ready", "running", "awaiting_author", "failed"]);

/** FOR-FR-EMCT: the refusals of a restart that leave the current run as it is. "unknown" says nothing of the run. */
const REFUSED_BEFORE_DISCARD: ReadonlySet<string> = new Set([
  "paused", "cost_gate", "unknown_item", "unknown", "no_project_open", "run_state_not_permitted",
  "not_approved", "no_change_request", "waiting", "held", "awaiting_merge", "merged", "dropped",
]);

export function FactoryRunTab({ target }: { target: RunTarget }) {
  const tabId = factoryTabId(target);
  const [selectedRunId, setSelectedRunId] = useState(target.runId);
  const data = useRunTabData(selectedRunId);
  const state = data.state.data;
  const plan = data.plan.data;
  const agents = useProjectAgents();
  const column = factoryColumn(`run:${selectedRunId}`);
  // FFL-FR-OOPM / FFL-FR-GXXV: the split and the hidden state are kept per surface kind.
  const split = useDiscussionSplit(factoryKindColumn("run"));
  const [busy, setBusy] = useState(false);
  const [refusal, setRefusal] = useState<{ runId: string; message: string } | null>(null);
  const [confirming, setConfirming] = useState<"restart" | "discard" | null>(null);
  const [focus, setFocus] = useState(0);
  const [gateKey, setGateKey] = useState(0);
  const [, setTransfers] = useState(0);
  const [openLog, setOpenLog] = useState<{ stageId: string; pass: number | null; opener: HTMLElement | null } | null>(null);
  const pressedRef = useRef<PressedAction | null>(null);
  const regionRef = useRef<HTMLDivElement>(null);
  const now = useMemo(() => new Date(), [data.runs]);

  // FRT-FR-RMCU: an open focuses the tab on its view, also where the tab is open.
  const version = useTabViewVersion();
  // INB-FR-XMNU: the note or the follow-up that an open asks to bring into view.
  const [entry, setEntry] = useState<string | null>(null);
  useEffect(() => {
    const view = takeTabView(tabId);
    const asked = takeTabView(runEntryRequestId(tabId));
    if (!view && !asked) return;
    setSelectedRunId(target.runId);
    if (view === "cost_gate") setGateKey((n) => n + 1);
    if (asked) setEntry(asked);
  }, [tabId, target.runId, version]);
  useEffect(() => {
    setConfirming(null);
    setRefusal(null);
    setOpenLog(null);
  }, [selectedRunId]);

  const run = data.runs.get(selectedRunId) ?? null;
  // INB-FR-XMNU: the entry comes into view, and takes the focus, once the
  // region shows it. A run that is not read yet keeps the request.
  const reread = useRef<string | null>(null);
  const [rereads, setRereads] = useState(0);
  const { reloadRuns } = data;
  useEffect(() => {
    if (!entry || selectedRunId !== target.runId || !run) return;
    const node = entryElement(regionRef.current, entry);
    // A tab that holds an older read of the run reads it once more, because
    // the inbox can name an entry that came after that read.
    if (!node && reread.current !== entry) {
      reread.current = entry;
      void reloadRuns().finally(() => setRereads((n) => n + 1));
      return;
    }
    // A run that does not hold the entry after that read ends the request,
    // so a later read that adds it takes no focus the author did not ask for.
    reread.current = null;
    setEntry(null);
    if (!node) return;
    bringIntoView(node, true);
    clearOfFoot(node);
    node.focus({ preventScroll: true });
    logDebug(["frontend"], "run tab entry brought into view", { runId: selectedRunId });
  }, [entry, run, selectedRunId, target.runId, reloadRuns, rereads]);
  const item = state?.items.find((i) => i.runs.includes(selectedRunId)) ?? null;
  const labels = useMemo(() => (state ? taskLabels(state, plan) : new Map<string, string>()), [state, plan]);
  const label = (id: string) => labels.get(id) ?? id;
  const titleOf = (id: string) => itemName(plan, state ?? null, id);
  const cite = item ? citation(item, label(item.itemId)) : "";
  // FRT-FR-IJQX: why the task takes no restart, or null.
  const noRestart = !item ? "This run belongs to no task of the plan." : RESTARTABLE.has(item.status) ? null : refusalWords(item.status);
  // FRT-FR-LVGG: a restart discards the latest run of the task where its work does not stand.
  const latest = item?.latestRun?.state ?? null;
  const replaces =
    latest !== null && latest !== "completed" && latest !== "waiting" && latest !== "discarded";

  // FRT-FR-BJFY: the label names the run of the tab, and says failed.
  const tabItem = state?.items.find((i) => i.runs.includes(target.runId)) ?? null;
  const tabRun = data.runs.get(target.runId) ?? null;
  const label0 = tabLabel(tabItem ? citation(tabItem, label(tabItem.itemId)) : "", tabRun, isAdhoc(tabItem));
  useEffect(() => {
    if (tabItem) relabelFactoryTab(target, label0);
  }, [target, label0, tabItem]);

  const milestoneName = data.milestoneSpend?.name || "project";
  const rows = useMemo(
    () => (state ? railRows(state, plan, data.milestoneSpend?.scope.kind === "milestone" ? data.milestoneSpend.scope.itemId : null, data.runs, selectedRunId) : []),
    [state, plan, data.milestoneSpend, data.runs, selectedRunId],
  );
  const waiting = useMemo(
    () => (state ? waitingRows(state, plan, data.milestoneSpend?.scope.kind === "milestone" ? data.milestoneSpend.scope.itemId : null, label) : []),
    // `label` reads the labels.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [state, plan, data.milestoneSpend, labels],
  );
  const inFlight = [...data.runs.values()].filter((r) => ["working", "reviewing", "proving"].includes(r.state)).length;

  /** The act of the run region (GRU-FR-KQPE), on the terms of the Runs panel. */
  const act: RunAct = async (what, action, pressed, onRefused, words = graduationErrorMessage) => {
    if (busy) return false;
    pressedRef.current = pressed ?? null;
    setBusy(true);
    setRefusal(null);
    try {
      await action();
      await data.reloadRuns();
      logInfo(["frontend"], "run tab act done", { runId: selectedRunId, what });
      return true;
    } catch (reason) {
      const message = words(refusalString(reason));
      logWarn(["frontend"], "run tab act refused", { runId: selectedRunId });
      if (onRefused) onRefused(message);
      else setRefusal({ runId: selectedRunId, message });
      return false;
    } finally {
      setBusy(false);
    }
  };

  // FRT-FR-LVGG: a new run of the same task on its task branch.
  const restart = async () => {
    if (!item) return;
    setConfirming(null);
    setBusy(true);
    try {
      await api.restartFactoryItem(item.itemId);
      logInfo(["frontend"], "factory run restarted", { runId: selectedRunId, outcome: "started" });
      showFactoryDone("Run restarted", "The branch and the change request stay the same.");
    } catch (e) {
      const code = factoryErrorCode(e);
      logWarn(["frontend"], "factory run restart refused", { runId: selectedRunId, outcome: code });
      // FRT-FR-WPNA: these are decided before the discard; every other refusal comes after it.
      // FOR-FR-NZEI: a task whose correction is gone waits for its merge again, so the work queue does not start it.
      const correction = Boolean(data.runs.get(item.latestRun?.runId ?? "")?.sentBackFromRunId);
      const next = correction ? "Send the task back again from its merge tab." : "Start the task again from the work queue.";
      const message = replaces && !REFUSED_BEFORE_DISCARD.has(code) ? `${refusalWords(code)} The earlier run is discarded. ${next}` : refusalWords(code);
      showFactoryRefusal("Run not restarted", { code, message });
    } finally {
      setBusy(false);
      void data.reloadRuns();
      data.state.refresh();
    }
  };

  // FRT-FR-AYNV: Discard after the confirmation of GRU.
  const discard = async () => {
    setConfirming(null);
    const ok = await act("Discarded the run.", () => api.discardGraduationRun(selectedRunId));
    logInfo(["frontend"], "factory run discarded", { runId: selectedRunId, outcome: ok ? "discarded" : "refused" });
  };

  // FRT-FR-TEHT: Amend the HLD opens the cited feature in the HLD editor.
  const amend = async () => {
    const featureId = item?.hld[0];
    if (!featureId) return;
    try {
      const index = await api.loadHldIndex();
      const file = index.files.find((f) => f.features.some((x) => x.id === featureId));
      if (file) openHldFile(file.path, { featureId });
      else showFactoryRefusal("HLD not opened", { code: "unknown_feature", message: "The feature is in no HLD file." });
    } catch (e) {
      showFactoryRefusal("HLD not opened", e);
    }
  };

  const showDiscussion = () => {
    if (split.view.hidden) split.toggleDiscussion();
    setFocus((n) => n + 1);
  };

  // FRT-FR-BAOS: the answering surface, or Continue of a run whose budget was spent.
  const answer = () => {
    const region = regionRef.current;
    region?.scrollIntoView?.({ block: "start" });
    const control =
      region?.querySelector<HTMLElement>("[data-testid='graduation-escalation'] button, [data-testid='graduation-escalation'] input") ??
      region?.querySelector<HTMLElement>("[data-action='continue']");
    control?.focus();
  };

  if (!state || !run) {
    return (
      <p className="rmp-note" role="status">
        {data.state.error ?? data.runsError ?? (state && data.runs.size > 0 ? "This run is not in the project." : "Reading the run…")}
      </p>
    );
  }

  const failure = showsFailure(run);
  const surface = failure ? "failure" : "run";
  const discussionTarget: FactoryDiscussionTarget = { kind: "factory", surface, subject: selectedRunId };
  const agent = nicknameOf(agents, state.roles.floor ?? state.roles.planning) ?? "agent";
  const question = openQuestion(run);
  const removed = runsRemovedByDiscard({ projectKey: run.projectKey, runs: [...data.runs.values()] }, run);
  const branch = item?.taskBranch ?? run.streamName ?? null;
  const reviewWords = item ? profileOf(item, "review", data.integrations).words : "";
  // FRT-FR-HQHM: the scope that reached its limit, else the milestone, so a raise keeps the banner for Resume.
  const gateScope = data.gate ?? data.milestoneSpend;
  const logStage = openLog
    ? stagesWithLogAccess(stageDescriptorsFor(run), run.logs).find((st) => st.id === openLog.stageId && st.activatable) ?? null
    : null;

  return (
    <div className="rmp-tab fac-run" data-testid="factory-run-tab">
      {gateScope && (
        <CostGate
          key={gateKey}
          scope={gateScope.scope}
          scopeName={gateScope.name}
          spend={gateScope.spend}
          inFlight={inFlight}
          paused={state.paused}
          runId={selectedRunId}
          onChanged={data.reloadSpend}
        />
      )}
      <div className="editor__toolbar rmp-tab__toolbar">
        <div className="editor__band-surface" />
        <div className="editor__actions">
          <SplitControls
            ratio={split.view.ratio}
            hidden={split.view.hidden}
            onRatioChange={split.setRatio}
            onToggle={split.toggleDiscussion}
            toggleTestId="frt-discussion-toggle"
          />
        </div>
      </div>
      <div className="fac-cr__body">
        <RunRail
          milestoneName={milestoneName}
          capacity={data.capacity}
          rows={rows}
          waiting={waiting}
          selectedRunId={selectedRunId}
          label={label}
          titleOf={titleOf}
          now={now}
          onSelect={setSelectedRunId}
        />
        <div
          className="dds-split rmp-tab__split"
          ref={split.splitRef}
          style={{ gridTemplateColumns: split.view.hidden ? "1fr" : gridTemplate(split.view.ratio) }}
          data-discussion={split.view.hidden ? "hidden" : "shown"}
        >
          <div className="rmp-tab__doc fac-run__main">
            <div className="fac-run__scroll">
              <header className="fac-run__head" data-testid="frt-head">
                {failure && <span className="badge badge--danger">failed</span>}
                <h2 className="fac-run__title">{item ? titleOf(item.itemId) : run.input?.draftName}</h2>
                <span className="fac-run__meta">{[cite, item?.taskBranch].filter(Boolean).join(" · ")}</span>
                {/* FRT-FR-AHWO: an ad-hoc item cites no HLD feature. */}
                {isAdhoc(item) && <span className="badge badge--warn">off-HLD</span>}
                <span className="fac-cr__spacer" />
                <button type="button" className="btn btn--sm" disabled={busy || !canPause(run)} onClick={() => void act("Paused the run.", () => api.pauseGraduationRun(selectedRunId))}>
                  Pause
                </button>
                <button type="button" className="btn btn--ghost btn--sm" disabled={busy || noRestart !== null} title={noRestart ?? undefined} onClick={() => setConfirming("restart")}>
                  Restart
                </button>
                <button type="button" className="btn btn--danger btn--sm" disabled={busy || run.state === "discarded" || isDoneState(run.state) || holdsOpenPullRequest(run)} onClick={() => setConfirming("discard")}>
                  Discard
                </button>
              </header>
              {confirming && (
                <div className="graduation-restart" role="group" aria-label={confirming === "restart" ? "Confirm restart" : "Confirm discard"} data-testid="frt-confirm">
                  <p className="graduation-restart__ask">
                    {confirming === "restart"
                      ? `Start a new run of this task on ${item?.taskBranch ?? "its task branch"}? The branch and its work stay, and the change request stays the same.${replaces ? " The current run is discarded." : ""}`
                      : `Discard this run? ${removalStatement(removed)}`}
                  </p>
                  <div className="graduation-restart__actions">
                    <button type="button" className="btn btn--sm btn--ghost" onClick={() => setConfirming(null)}>
                      Cancel
                    </button>
                    <button
                      type="button"
                      className={confirming === "restart" ? "btn btn--sm btn--primary" : "btn btn--sm btn--danger"}
                      disabled={busy}
                      onClick={() => void (confirming === "restart" ? restart() : discard())}
                    >
                      {confirming === "restart" ? "Restart" : "Discard run"}
                    </button>
                  </div>
                </div>
              )}
              <MaintainerActions runId={selectedRunId} />
              {failure && (
                <FailureView
                  headline={failureHeadline(run, waitersOf(state, item?.itemId ?? "").map((id) => citation(state.items.find((i) => i.itemId === id)!, label(id))))}
                  actions={{
                    onAnswer: budgetSpent(run) ? answer : null,
                    answerReason: run.state === "failed" ? "A failed run cannot continue. Restart it, or re-plan the task." : null,
                    onRestart: () => setConfirming("restart"),
                    onReplan: () => item && void openChangeRequestTab(item.itemId),
                    onAmend: item?.hld[0] ? () => void amend() : null,
                  }}
                />
              )}
              <div className="graduation__run fac-run__region" ref={regionRef} data-testid="frt-region">
                <RunRegion
                  run={run}
                  runs={[...data.runs.values()]}
                  queue={{ projectKey: run.projectKey, runs: [...data.runs.values()] }}
                  capacity={data.capacity}
                  busy={busy}
                  act={act}
                  onActivateStage={(stageId, pass = null) => {
                    // GLW-FR-ALZI / SNV-FR-56: the log window is a floating overlay.
                    announceModalOpening();
                    setOpenLog({ stageId, pass, opener: document.activeElement as HTMLElement | null });
                  }}
                  onAnswered={() => void data.reloadRuns()}
                  onRestarted={(created: GraduationRun) => setSelectedRunId(created.id)}
                  refusal={refusal?.runId === selectedRunId ? refusal.message : null}
                  // FRT-FR-KFTA / MGD-FR-WNWC: the Merge box opens the merge
                  // decision where the task waits for its merge.
                  mergeStep={{
                    onOpen:
                      item?.status === "awaiting_merge"
                        ? () => openFactoryTab({ kind: "merge", itemId: item.itemId })
                        : null,
                  }}
                  reviewProfile={reviewWords || null}
                  pressedRef={pressedRef}
                  openRestart={false}
                  onRestartOpened={() => {}}
                  escalationAside={
                    <div className="fac-run__aside" data-testid="frt-answer-aside">
                      <button type="button" className="btn btn--ghost btn--sm" onClick={showDiscussion}>
                        Ask @{agent}
                      </button>
                      <p className="fac-run__note">{CONTINUE_LINE}</p>
                    </div>
                  }
                />
              </div>
              {!failure && <LiveOutput run={run} sandbox={data.isolation?.settings.mode ?? null} branch={branch} />}
            </div>
          </div>
          <Splitter ratio={split.view.ratio} onChange={split.setRatio} boundsRef={split.splitRef} hidden={split.view.hidden} />
          <FactoryFloorColumn
            target={discussionTarget}
            column={column}
            selection={{ runId: selectedRunId, ...(item ? { itemId: item.itemId } : {}) }}
            fallbackSees={[
              { kind: "run", label: `run ${cite}`, ref: selectedRunId },
              ...(question ? [{ kind: "question", label: "question", ref: null }] : []),
              ...(failure ? [{ kind: "verdicts", label: `${run.observability?.passes?.length ?? 0} verdicts`, ref: null }] : []),
              { kind: "cr", label: "CR text", ref: null },
              ...(item?.hld[0] ? [{ kind: "hld", label: `HLD ${item.hld[0]}`, ref: null }] : []),
              { kind: "isolation", label: "no source code", ref: null },
            ]}
            hidden={split.view.hidden}
            focusSignal={focus}
            noun="run"
            ownerLabel="Run"
            subject={failure ? "this failure" : "this run"}
            testId="frt-discussion"
            accessory={(threads, selected) => {
              // FRT-FR-BJLJ: the newest agent message that names an option of the open question.
              if (!question) return null;
              const thread = threads.find((t) => t.id === selected);
              const message = thread ? newestAgentMessage(thread.comments) : null;
              if (!message) return null;
              const options = namedOptions(message.body, question.options);
              if (options.length === 0) return null;
              return (
                <span className="fac-run__transfer">
                  {options.map((n) => (
                    <button
                      key={n}
                      type="button"
                      className="btn btn--sm"
                      onClick={() => {
                        putOption(run.id, question.position, n, message.body);
                        logInfo(["frontend"], "option put in the answer", { runId: run.id, option: n });
                        setTransfers((x) => x + 1);
                      }}
                    >
                      Put option {n} in my answer
                    </button>
                  ))}
                </span>
              );
            }}
          />
        </div>
      </div>
      {logStage && (
        <GraduationLogWindow
          key={`${run.id}-${logStage.id}`}
          run={run}
          stage={logStage}
          pass={openLog?.pass ?? null}
          returnFocus={openLog?.opener ?? null}
          onClose={() => setOpenLog(null)}
        />
      )}
    </div>
  );
}
