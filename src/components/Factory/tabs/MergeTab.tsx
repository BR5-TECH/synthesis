/**
 * The merge decision tab (`MGD-merge-decision.md`): the proof of delivery of
 * one task in the restricted viewer, the facts of the merge, and the decision
 * bar where the author merges, sends the task back, or publishes the proof.
 * Each write to a main branch goes through the confirmation of
 * `MBW-main-branch-write.md`. The docked Factory discussion of the surface
 * `merge` stands at the trailing side (MGD-FR-MZKA).
 */
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";

import * as api from "../../../api";
import { logInfo, logWarn } from "../../../logging";
import { factoryColumn, factoryKindColumn } from "../../../state/discussionColumn";
import { factoryErrorCode } from "../../../state/factoryErrors";
import { loadFactoryPlan } from "../../../state/factoryPlan";
import { openBranchChanges, relabelFactoryTab, routeFactoryFromTab } from "../../../state/factoryTabs";
import { showFactoryDone, showFactoryRefusal } from "../../../state/factoryToasts";
import { WRITE_CANCELLED } from "../../../state/mainBranchWrite";
import type { FactoryDiscussionTarget, FactoryTabTarget, MergeOutcome, MergePublication, MergeWrite } from "../../../types";
import { Splitter, useDiscussionSplit } from "../../DraftDiscussion";
import { SplitControls } from "../../DraftDiscussion/SplitControls";
import { gridTemplate } from "../../DraftDiscussion/ratio";
import { isWebLink, proofSize, ProofViewer } from "../../ProofViewer";
import { FactoryFloorColumn } from "../floor/FactoryFloorColumn";
import { useFactoryLoad } from "../useFactoryLoad";
import { MergeDecisionBar, MergeWriteRows } from "./MergeDecisionBar";
import { mergeWithConfirmations, publishWithConfirmation, refusalWrites } from "./mergeFlow";
import {
  closedElsewhere,
  factLine,
  mergeQuestion,
  mergeTabLabel,
  outcomeLine,
  partialFailure,
  unblocked,
} from "./mgdModel";
import { citation, taskLabels } from "./tabModel";

type MergeTarget = Extract<FactoryTabTarget, { kind: "merge" }>;

export function MergeTab({ target }: { target: MergeTarget }) {
  const itemId = target.itemId;
  const state = useFactoryLoad("factory_state", api.getFactoryState, { enabled: true, events: ["factory"] });
  const plan = useFactoryLoad("factory_plan", loadFactoryPlan, { enabled: true, events: ["factory"] });
  const item = state.data?.items.find((i) => i.itemId === itemId) ?? null;
  const runId = item?.runs[item.runs.length - 1] ?? null;
  const taskBranch = item?.taskBranch ?? null;
  // FOR-FR-OANR removes the task branch after the merge; the write rows of the outcome still name it.
  const [knownBranch, setKnownBranch] = useState<string | null>(taskBranch);
  if (taskBranch !== null && taskBranch !== knownBranch) setKnownBranch(taskBranch);
  const loadRun = useCallback(() => (runId ? api.getGraduationRun(runId) : Promise.resolve(null)), [runId]);
  const run = useFactoryLoad("merge_run", loadRun, { enabled: runId !== null, key: runId ?? "", events: ["factory"] });
  const proofSaved = run.data?.proof?.state === "saved";
  const loadProof = useCallback(() => api.readProof(runId ?? ""), [runId]);
  // MGD-FR-JLTK: the proof that the run made.
  const proof = useFactoryLoad("merge_proof", loadProof, { enabled: runId !== null && proofSaved, key: runId ?? "" });
  // The base branch is read for the branch the tab knows, so the outcome still names it after the branch is removed.
  const loadCompare = useCallback(() => api.listBranchCompareFiles(knownBranch ?? "", "local"), [knownBranch]);
  const compare = useFactoryLoad("merge_compare", loadCompare, { enabled: knownBranch !== null, key: knownBranch ?? "" });

  const column = factoryColumn(`merge:${itemId}`);
  // FFL-FR-OOPM / FFL-FR-GXXV: the split and the hidden state are kept per surface kind.
  const split = useDiscussionSplit(factoryKindColumn("merge"));
  const [publication, setPublication] = useState<MergePublication>("commit");
  const [busy, setBusy] = useState(false);
  const [outcome, setOutcome] = useState<MergeOutcome | null>(null);
  const [writes, setWrites] = useState<MergeWrite[]>([]);
  const [failure, setFailure] = useState<string | null>(null);
  const [published, setPublished] = useState<string | null>(null);
  const [link, setLink] = useState<string | null>(null);
  // MBW: the write dialog gives the focus back to the tab when it closes.
  const [refocus, setRefocus] = useState(0);
  const tabRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (refocus === 0) return;
    const active = document.activeElement;
    if (active && active !== document.body && tabRef.current?.contains(active)) return;
    const root = tabRef.current;
    const target =
      root?.querySelector<HTMLElement>("[data-action='merge']:not([disabled])") ??
      root?.querySelector<HTMLElement>("[data-testid='mgd-outcome'], [data-testid='mgd-failure']");
    target?.focus();
  }, [refocus]);

  const labels = useMemo(() => (state.data ? taskLabels(state.data, plan.data) : new Map<string, string>()), [state.data, plan.data]);
  const cite = item ? citation(item, labels.get(item.itemId) ?? item.itemId) : "";
  const title = plan.data?.byId.get(itemId)?.name ?? cite ?? itemId;
  // MGD-FR-EZCM: the base branch comes from the compare read. Until it is known,
  // nothing merges into it and no diff opens against it.
  const knownBase = compare.data?.base || null;
  const base = knownBase ?? "the base branch";

  // MGD-FR-CPMO.
  useEffect(() => {
    if (state.data) relabelFactoryTab(target, mergeTabLabel(cite));
  }, [target, cite, state.data]);

  // MGD-FR-LVQK: a task merged or sent back in another surface closes the bar.
  const elsewhere = outcome ? null : state.data ? closedElsewhere(item) : null;
  const decided = outcome !== null && outcome.result !== "conflicted";
  const barOpen = !decided && elsewhere === null && failure === null;

  const fields = { itemId, taskBranch: taskBranch ?? "", base };
  const merge = async () => {
    if (busy || !knownBase) return;
    setBusy(true);
    try {
      // MGD-FR-EZCM: the base branch is the one main branch the surface knows.
      // MGD-FR-XSUG: a refusal that asks for a confirmation shows the writes of the merge.
      const result = await mergeWithConfirmations(itemId, publication, [{ branch: knownBase }], setWrites);
      if (result === WRITE_CANCELLED) return;
      logInfo(["frontend"], "factory task merge", { ...fields, outcome: result.result });
      setOutcome(result);
      setWrites(result.writes ?? []);
      if (result.result === "merged") showFactoryDone(`Merged into ${base}`);
      else if (result.result === "conflicted") showFactoryDone("A merge run resolves the conflict");
    } catch (e) {
      logWarn(["frontend"], "factory task merge refused", { ...fields, outcome: factoryErrorCode(e) });
      // FOR-FR-CIIC: each merge refusal carries the writes of the merge.
      const failed = refusalWrites(e) ?? [];
      setWrites(failed);
      // MGD-FR-YUGW / MBW-FR-OMDO: a later write failed after an earlier one.
      if (partialFailure(failed)) setFailure("The merge stopped after a write. Nothing was reverted.");
      else showFactoryRefusal("Not merged", e);
    } finally {
      setBusy(false);
      setRefocus((n) => n + 1);
      state.refresh();
    }
  };

  // MGD-FR-MWJB.
  const sendBack = async () => {
    setBusy(true);
    try {
      const result = await api.startFactoryRuns([itemId], []);
      const refused = result.refused.find((r) => r.itemId === itemId);
      logInfo(["frontend"], "factory task sent back", { ...fields, outcome: refused ? refused.reason : "started" });
      if (refused) showFactoryRefusal("Not sent back", refused.reason);
      else showFactoryDone("Sent back. A new run of the task starts.");
    } catch (e) {
      logWarn(["frontend"], "factory task send back refused", { ...fields, outcome: factoryErrorCode(e) });
      showFactoryRefusal("Not sent back", e);
    } finally {
      setBusy(false);
      state.refresh();
    }
  };

  // MGD-FR-MSOM.
  const publish = async () => {
    if (!runId) return;
    setBusy(true);
    try {
      const result = await publishWithConfirmation(runId);
      if (result === WRITE_CANCELLED) return;
      logInfo(["frontend"], "proof published", { itemId, runId, outcome: "published" });
      setPublished(result.url);
      showFactoryDone("Proof published");
    } catch (e) {
      logWarn(["frontend"], "proof publish refused", { itemId, runId, outcome: factoryErrorCode(e) });
      showFactoryRefusal("Proof not published", e);
    } finally {
      setBusy(false);
    }
  };

  // MGD-FR-VQTP.
  const restartProof = async () => {
    if (!runId) return;
    setBusy(true);
    try {
      await api.restartProofStep(runId);
      logInfo(["frontend"], "proof step restarted", { itemId, runId, outcome: "restarted" });
      showFactoryDone("The proof is made again");
      run.refresh();
    } catch (e) {
      logWarn(["frontend"], "proof step restart refused", { itemId, runId, outcome: factoryErrorCode(e) });
      showFactoryRefusal("The proof is not made again", e);
    } finally {
      setBusy(false);
    }
  };

  const discussionTarget = useMemo<FactoryDiscussionTarget>(() => ({ kind: "factory", surface: "merge", subject: itemId }), [itemId]);

  if (!state.data) {
    return (
      <p className="rmp-note" role="status">
        {state.error ?? "Reading the merge…"}
      </p>
    );
  }

  const conflictRun = outcome?.result === "conflicted" ? outcome.mergeRunId : null;
  return (
    <div className="rmp-tab fac-mgd" data-testid="merge-tab" ref={tabRef}>
      <div className="editor__toolbar rmp-tab__toolbar">
        <div className="editor__band-surface fac-mgd__band">
          <span className="chip-type" data-testid="mgd-chip">
            DOC
          </span>
          <span className="fac-mgd__head-line">
            Restricted viewer: agent output, scripts off
            {proof.data && (
              <span className="fac-mgd__path" data-testid="mgd-proof-path">
                {" "}
                · {proof.data.path} · {proofSize(proof.data.size)}
              </span>
            )}
          </span>
          {taskBranch && (
            <button
              type="button"
              className="btn btn--ghost btn--sm"
              disabled={!knownBase}
              onClick={() => knownBase && void openBranchChanges(knownBase)}
            >
              Open diff
            </button>
          )}
        </div>
        <div className="editor__actions">
          <SplitControls
            ratio={split.view.ratio}
            hidden={split.view.hidden}
            onRatioChange={split.setRatio}
            onToggle={split.toggleDiscussion}
            toggleTestId="mgd-discussion-toggle"
          />
        </div>
      </div>
      <div
        className="dds-split rmp-tab__split"
        ref={split.splitRef}
        style={{ gridTemplateColumns: split.view.hidden ? "1fr" : gridTemplate(split.view.ratio) }}
        data-discussion={split.view.hidden ? "hidden" : "shown"}
      >
        <div className="rmp-tab__doc fac-mgd__doc">
          {link && (
            <div className="fac-mgd__link" role="group" aria-label="Open a link" data-testid="mgd-link-confirm">
              <p className="fac-mgd__link-line">Open {link} in the system browser?</p>
              <button type="button" className="btn btn--ghost btn--sm" onClick={() => setLink(null)}>
                Cancel
              </button>
              <button
                type="button"
                className="btn btn--primary btn--sm"
                onClick={() => {
                  const href = link;
                  setLink(null);
                  logInfo(["frontend"], "proof link opened", { itemId });
                  void openUrl(href).catch(() => logWarn(["frontend"], "proof link not opened", { itemId }));
                }}
              >
                Open
              </button>
            </div>
          )}
          <div className="fac-mgd__viewer">
            {proof.data ? (
              <ProofViewer
                html={proof.data.html}
                title={`Proof of delivery · ${cite}`}
                onLink={(href) => {
                  // MGD-FR-VNKF: a link never navigates the frame; a web link asks first.
                  if (isWebLink(href)) setLink(href);
                }}
              />
            ) : run.data && !proofSaved ? (
              <div className="fac-mgd__missing" role="status" data-testid="mgd-proof-missing">
                <p>This run has no proof of delivery. You can still decide the merge.</p>
                <button type="button" className="btn btn--sm" disabled={busy} onClick={() => void restartProof()}>
                  Make the proof again
                </button>
              </div>
            ) : (
              <p className="rmp-note" role="status">
                {proof.error ?? run.error ?? "Reading the proof…"}
              </p>
            )}
          </div>
          {outcome && (
            <p className="fac-mgd__outcome" role="status" data-testid="mgd-outcome" tabIndex={-1}>
              {outcomeLine(outcome, base, unblocked(state.data.items, itemId).map((id) => labels.get(id) ?? id))}
              {conflictRun && (
                <button type="button" className="btn btn--ghost btn--sm" onClick={() => routeFactoryFromTab({ kind: "run", runId: conflictRun, view: "run" })}>
                  Show the merge run
                </button>
              )}
            </p>
          )}
          {/* MGD-FR-XSUG / MGD-FR-EAYS: the bar closes after the merge; its write rows stay with the outcome. */}
          {outcome && !barOpen && knownBranch !== null && <MergeWriteRows writes={writes} taskBranch={knownBranch} />}
          {elsewhere && (
            <p className="fac-mgd__outcome" role="status" data-testid="mgd-elsewhere">
              {elsewhere}
            </p>
          )}
          {failure && (
            <p className="fac-mgd__outcome" role="alert" data-testid="mgd-failure" tabIndex={-1}>
              {failure}
            </p>
          )}
          {published && (
            <p className="fac-mgd__outcome" role="status" data-testid="mgd-published">
              Published at {published}
            </p>
          )}
          {taskBranch !== null && compare.error && !knownBase && (
            <p className="fac-mgd__outcome" role="alert" data-testid="mgd-compare-error">
              The base branch could not be read. {compare.error}
            </p>
          )}
          {(barOpen || failure) && taskBranch !== null && (
            <MergeDecisionBar
              question={mergeQuestion(title, base)}
              facts={factLine({ taskBranch, base, commits: run.data ? run.data.commits.length : null, run: run.data })}
              base={base}
              taskBranch={taskBranch}
              writes={writes}
              publication={publication}
              onPublication={setPublication}
              busy={busy || failure !== null}
              canPublish={proofSaved}
              canMerge={knownBase !== null}
              onMerge={() => void merge()}
              onSendBack={() => void sendBack()}
              onPublish={() => void publish()}
            />
          )}
        </div>
        <Splitter ratio={split.view.ratio} onChange={split.setRatio} boundsRef={split.splitRef} hidden={split.view.hidden} />
        <FactoryFloorColumn
          target={discussionTarget}
          column={column}
          selection={{ itemId, ...(runId ? { runId } : {}) }}
          fallbackSees={[
            { kind: "proof", label: `proof ${cite}`, ref: null },
            { kind: "verdicts", label: "verdicts", ref: null },
            ...(item?.hld[0] ? [{ kind: "hld", label: `HLD ${item.hld[0]}`, ref: item.hld[0] }] : []),
            { kind: "isolation", label: "no source code", ref: null },
          ]}
          hidden={split.view.hidden}
          focusSignal={0}
          noun="merge"
          ownerLabel="Merge"
          subject="this merge"
          testId="mgd-discussion"
        />
      </div>
    </div>
  );
}
