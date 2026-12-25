/**
 * The merge decision tab (`MGD-merge-decision.md`): the proof of delivery of
 * one task in the restricted viewer, and the pull request bar where the author
 * follows the pull request, sends the task back, or publishes the proof. The
 * tab merges nothing: the pull request merges on GitHub. The publication of a
 * proof goes through the confirmation of `MBW-main-branch-write.md`. The
 * docked Factory discussion of the surface `merge` stands at the trailing side
 * (MGD-FR-MZKA).
 */
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";

import * as api from "../../../api";
import { logInfo, logWarn } from "../../../logging";
import { factoryColumn, factoryKindColumn } from "../../../state/discussionColumn";
import { factoryErrorCode } from "../../../state/factoryErrors";
import { loadFactoryPlan } from "../../../state/factoryPlan";
import { openBranchChanges, relabelFactoryTab } from "../../../state/factoryTabs";
import { showFactoryDone, showFactoryRefusal } from "../../../state/factoryToasts";
import { WRITE_CANCELLED } from "../../../state/mainBranchWrite";
import { proofCode, proofRefusal } from "../../../state/proofText";
import type { FactoryDiscussionTarget, FactoryTabTarget, MergeReason, ProofRecord, RunPullRequestStatus } from "../../../types";
import { Splitter, useDiscussionSplit } from "../../DraftDiscussion";
import { SplitControls } from "../../DraftDiscussion/SplitControls";
import { gridTemplate } from "../../DraftDiscussion/ratio";
import { isWebLink, proofSize, ProofViewer } from "../../ProofViewer";
import { FactoryFloorColumn } from "../floor/FactoryFloorColumn";
import { useFactoryLoad } from "../useFactoryLoad";
import { refusalWords } from "./btdModel";
import { MergeDecisionBar } from "./MergeDecisionBar";
import { publishWithConfirmation } from "./mergeFlow";
import {
  assistWords,
  closedElsewhere,
  factLine,
  mergedByWords,
  mergedLine,
  mergeRefusalWords,
  mergeTabLabel,
  noteWords,
  pullRequestOf,
  READ_FAILED_LINE,
  unblocked,
} from "./mgdModel";
import { citation, taskLabels } from "./tabModel";

type MergeTarget = Extract<FactoryTabTarget, { kind: "merge" }>;

/** MGD-FR-VQTP: why a run with no stored proof has none. */
function noProofWords(record: ProofRecord | null): string {
  if (!record || record.state === "off") return "This run made no proof of delivery.";
  if (record.state === "pending" || record.state === "running") return "The proof of this run is being made.";
  return "The run records no source draft, so it has no stored proof.";
}

export function MergeTab({ target }: { target: MergeTarget }) {
  const itemId = target.itemId;
  const state = useFactoryLoad("factory_state", api.getFactoryState, { enabled: true, events: ["factory"] });
  const plan = useFactoryLoad("factory_plan", loadFactoryPlan, { enabled: true, events: ["factory"] });
  const item = state.data?.items.find((i) => i.itemId === itemId) ?? null;
  const runId = item?.runs[item.runs.length - 1] ?? null;
  const taskBranch = item?.taskBranch ?? null;
  // FOR-FR-OANR removes the task branch after the merge; the bar still names it.
  const [knownBranch, setKnownBranch] = useState<string | null>(taskBranch);
  if (taskBranch !== null && taskBranch !== knownBranch) setKnownBranch(taskBranch);
  const loadRun = useCallback(() => (runId ? api.getGraduationRun(runId) : Promise.resolve(null)), [runId]);
  const run = useFactoryLoad("merge_run", loadRun, { enabled: runId !== null, key: runId ?? "", events: ["factory", "run"] });
  const record = run.data?.proof ?? null;
  const proofSaved = record?.state === "saved" && !!record.draftId;
  // MGD-FR-VQTP: a refused read answers its reason in words.
  const loadProof = useCallback(
    () =>
      api.readProof(runId ?? "").then(
        (page) => ({ page, refusal: null }),
        (e: unknown) => {
          logWarn(["frontend"], "proof read refused", { runId, code: proofCode(e) });
          return { page: null, refusal: proofRefusal(e) };
        },
      ),
    [runId],
  );
  // MGD-FR-JLTK: the stored proof that the run made.
  const proof = useFactoryLoad("merge_proof", loadProof, { enabled: runId !== null && proofSaved, key: runId ?? "" });
  const page = proof.data?.page ?? null;
  // MGD-FR-IACG: the pull request of the latest run, read when the tab opens and on each run change.
  const loadPullRequest = useCallback(() => api.getRunPullRequest(runId ?? ""), [runId]);
  const read = useFactoryLoad("merge_pull_request", loadPullRequest, {
    enabled: runId !== null,
    key: runId ?? "",
    events: ["factory", "run"],
  });
  // MGD-FR-ANGW: the answer of Read state now shows until a later read arrives.
  const [fresh, setFresh] = useState<{ runId: string; status: RunPullRequestStatus } | null>(null);
  useEffect(() => setFresh(null), [read.data]);
  const status: RunPullRequestStatus | null = fresh && fresh.runId === runId ? fresh.status : read.data;
  const pullRequest = pullRequestOf(status);
  const base = pullRequest?.base ?? status?.targetBranch ?? null;
  const head = pullRequest?.head ?? knownBranch;

  const column = factoryColumn(`merge:${itemId}`);
  // FFL-FR-OOPM / FFL-FR-GXXV: the split and the hidden state are kept per surface kind.
  const split = useDiscussionSplit(factoryKindColumn("merge"));
  const [busy, setBusy] = useState(false);
  const [readFailed, setReadFailed] = useState<string | null>(null);
  const [mergeRefusal, setMergeRefusal] = useState<string | null>(null);
  const [published, setPublished] = useState<string | null>(null);
  const [link, setLink] = useState<string | null>(null);
  // MBW: the write dialog gives the focus back to the tab when it closes.
  const [refocus, setRefocus] = useState(0);
  const tabRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (refocus === 0) return;
    const active = document.activeElement;
    if (active && active !== document.body && tabRef.current?.contains(active)) return;
    tabRef.current?.querySelector<HTMLElement>("[data-action='primary']:not([disabled])")?.focus();
  }, [refocus]);

  const labels = useMemo(() => (state.data ? taskLabels(state.data, plan.data) : new Map<string, string>()), [state.data, plan.data]);
  const cite = item ? citation(item, labels.get(item.itemId) ?? item.itemId) : "";

  // MGD-FR-CPMO.
  useEffect(() => {
    if (state.data) relabelFactoryTab(target, mergeTabLabel(cite));
  }, [target, cite, state.data]);

  // MGD-FR-LVQK: a task sent back in another surface closes the bar. A pull request that merged keeps it.
  const elsewhere = state.data ? closedElsewhere(item) : null;
  const barOpen = elsewhere === null;

  const fields = { itemId, taskBranch: head ?? "", base: base ?? "" };

  // MGD-FR-ANGW: read the state of the pull request now. A read that fails keeps the last state.
  const refreshState = async () => {
    if (!runId || busy) return;
    setBusy(true);
    try {
      const next = await api.refreshRunPullRequest(runId);
      logInfo(["frontend"], "pull request state read", { ...fields, outcome: next.pullRequest?.state ?? "none" });
      setFresh({ runId, status: next });
      setReadFailed(null);
    } catch (e) {
      logWarn(["frontend"], "pull request state read failed", { ...fields, outcome: factoryErrorCode(e) });
      setReadFailed(READ_FAILED_LINE);
    } finally {
      setBusy(false);
    }
  };

  // MGD-FR-INYI / MGD-FR-HZNK / MGD-FR-AZOQ: the click is the decision of the author.
  const merge = async (expectedHead: string, accept: MergeReason[]) => {
    if (busy) return;
    setBusy(true);
    setMergeRefusal(null);
    try {
      await api.mergeFactoryItem(itemId, expectedHead, accept);
      logInfo(["frontend"], "factory item merged", { ...fields, outcome: "merged", accepted: accept.join(",") });
      showFactoryDone("Merged");
    } catch (e) {
      logWarn(["frontend"], "factory merge refused", { ...fields, outcome: factoryErrorCode(e) });
      setMergeRefusal(mergeRefusalWords(e));
    } finally {
      setBusy(false);
      state.refresh();
      read.refresh();
    }
  };

  // MGD-FR-MJJU / MGD-FR-EKHS: make the pull request again.
  const createPullRequest = async () => {
    if (!runId || busy) return;
    setBusy(true);
    try {
      const next = await api.createRunPullRequest(runId);
      logInfo(["frontend"], "pull request created", { ...fields, outcome: next.pullRequest?.state ?? next.prNote ?? "none" });
      setFresh({ runId, status: next });
      setReadFailed(null);
      if (next.pullRequest) showFactoryDone(`Pull request #${next.pullRequest.number} is ${next.pullRequest.state}`);
      else showFactoryRefusal("Pull request not created", next.prNote ? noteWords(next.prNote) : "The pull request was not created.");
    } catch (e) {
      logWarn(["frontend"], "pull request creation refused", { ...fields, outcome: factoryErrorCode(e) });
      showFactoryRefusal("Pull request not created", e);
    } finally {
      setBusy(false);
      setRefocus((n) => n + 1);
    }
  };

  // MGD-FR-MWJB.
  const sendBack = async (instruction: string) => {
    setBusy(true);
    try {
      await api.sendBackFactoryItem(itemId, instruction);
      logInfo(["frontend"], "factory task sent back", { ...fields, outcome: "started" });
      showFactoryDone("Sent back. A new run corrects the work.");
      return true;
    } catch (e) {
      logWarn(["frontend"], "factory task send back refused", { ...fields, outcome: factoryErrorCode(e) });
      const code = factoryErrorCode(e);
      // MGD-FR-QHTL: the reason in words, and not the code of the core.
      showFactoryRefusal("Not sent back", { code, message: refusalWords(code) });
      return false;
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
      logInfo(["frontend"], "proof published", { ...fields, runId, outcome: "published" });
      setPublished(result.url);
      showFactoryDone("Proof published");
    } catch (e) {
      logWarn(["frontend"], "proof publish refused", { ...fields, runId, outcome: factoryErrorCode(e) });
      showFactoryRefusal("Proof not published", e);
    } finally {
      setBusy(false);
      setRefocus((n) => n + 1);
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
        {state.error ?? "Reading the pull request…"}
      </p>
    );
  }

  const unblocks = unblocked(state.data.items, itemId).map((id) => labels.get(id) ?? id);
  return (
    <div className="rmp-tab fac-mgd" data-testid="merge-tab" ref={tabRef}>
      <div className="editor__toolbar rmp-tab__toolbar">
        <div className="editor__band-surface fac-mgd__band">
          <span className="chip-type" data-testid="mgd-chip">
            DOC
          </span>
          <span className="fac-mgd__head-line">
            Restricted viewer: agent output, scripts off
            {page && (
              <span className="fac-mgd__path" data-testid="mgd-proof-size">
                {" "}
                · {proofSize(page.size)}
              </span>
            )}
          </span>
          {/* MGD-FR-LNQZ: the Changes panel in its branch mode, against the target branch of the run. */}
          <button
            type="button"
            className="btn btn--ghost btn--sm"
            disabled={!base}
            onClick={() => base && void openBranchChanges(base)}
          >
            Open diff
          </button>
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
            {page ? (
              <ProofViewer
                html={page.html}
                title={`Proof of delivery · ${cite}`}
                onLink={(href) => {
                  // MGD-FR-VNKF: a link never navigates the frame; a web link asks first.
                  if (isWebLink(href)) setLink(href);
                }}
              />
            ) : run.data && record?.state === "missing" && record.draftId ? (
              <div className="fac-mgd__missing" role="status" data-testid="mgd-proof-missing">
                <p>The proof of this run is missing. The pull request bar stays available.</p>
                <button type="button" className="btn btn--sm" disabled={busy} onClick={() => void restartProof()}>
                  Make the proof again
                </button>
              </div>
            ) : (run.data && !proofSaved) || proof.data?.refusal ? (
              <div className="fac-mgd__missing" role="status" data-testid="mgd-proof-none">
                <p>{proof.data?.refusal ?? noProofWords(record)} The pull request bar stays available.</p>
              </div>
            ) : (
              <p className="rmp-note" role="status">
                {proof.error ?? run.error ?? "Reading the proof…"}
              </p>
            )}
          </div>
          {elsewhere && (
            <p className="fac-mgd__outcome" role="status" data-testid="mgd-elsewhere">
              {elsewhere}
            </p>
          )}
          {published && (
            <p className="fac-mgd__outcome" role="status" data-testid="mgd-published">
              Published at {published}
            </p>
          )}
          {read.error && !status && (
            <p className="fac-mgd__outcome" role="alert" data-testid="mgd-read-error">
              The pull request could not be read. {read.error}
            </p>
          )}
          {barOpen && (
            <MergeDecisionBar
              pullRequest={pullRequest}
              note={status?.prNote ?? null}
              facts={factLine({ taskBranch: head, base, commits: run.data ? run.data.commits.length : null, run: run.data })}
              behaviors={run.data?.behaviors}
              assistLine={assistWords(run.data)}
              merge={item?.merge ?? null}
              mergeRefusal={mergeRefusal}
              onMerge={merge}
              mergedLine={`${mergedByWords(item)} ${mergedLine(base, unblocks)}`}
              readFailed={readFailed ?? (read.error && status ? READ_FAILED_LINE : null)}
              busy={busy}
              canPublish={page !== null}
              canSendBack={item?.status === "awaiting_merge"}
              onOpenPullRequest={setLink}
              onCreate={() => void createPullRequest()}
              onRefresh={() => void refreshState()}
              onSendBack={sendBack}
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
            { kind: "verdicts", label: "verdicts", ref: null },
            ...(item?.hld[0] ? [{ kind: "hld", label: `HLD ${item.hld[0]}`, ref: item.hld[0] }] : []),
            { kind: "isolation", label: "no source code", ref: null },
          ]}
          hidden={split.view.hidden}
          focusSignal={0}
          noun="merge"
          ownerLabel="Merge"
          subject="this pull request"
          testId="mgd-discussion"
        />
      </div>
    </div>
  );
}
