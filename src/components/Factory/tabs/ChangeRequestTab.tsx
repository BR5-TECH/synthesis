/**
 * The change request tab (`CRA-change-request-approval.md`): the change
 * requests of one feature in one list, the edges and the overlaps between them,
 * the text of the selected change request with its agents, and the decision
 * bar where the author approves it. The docked Factory discussion of the
 * surface `change_request` stands at the trailing side.
 */
import { useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";

import * as api from "../../../api";
import { logInfo, logWarn } from "../../../logging";
import { useProjectAgents } from "../../../state/agentRegistry";
import { factoryColumn, factoryKindColumn } from "../../../state/discussionColumn";
import { factoryErrorCode } from "../../../state/factoryErrors";
import { loadFactoryPlan } from "../../../state/factoryPlan";
import { takeTabView, useTabViewVersion } from "../../../state/factoryTabRequests";
import { factoryTabId, relabelFactoryTab } from "../../../state/factoryTabs";
import { showFactoryDone, showFactoryRefusal } from "../../../state/factoryToasts";
import type { FactoryDiscussionTarget, FactoryTabTarget } from "../../../types";
import { Splitter, useDiscussionSplit } from "../../DraftDiscussion";
import { SplitControls } from "../../DraftDiscussion/SplitControls";
import { gridTemplate } from "../../DraftDiscussion/ratio";
import { nicknameOf } from "../../Editor/hld/useHldEditor";
import { useFactoryLoad } from "../useFactoryLoad";
import { approvalRefusal, nextToApprove, SCOPE_LINE, STALE_PLAN, waitsForApproval } from "./craModel";
import { CrDocument, ProfileBlock } from "./CrDocument";
import { CrList } from "./CrList";
import { LinkChangeRequestDialog } from "./LinkChangeRequestDialog";
import { FactoryFloorColumn } from "../floor/FactoryFloorColumn";
import { useCrTitles } from "./useCrTitles";
import { citation, edgesAmong, overlapsAmong, proposedAmong, taskLabels, tasksOf, type Edge } from "./tabModel";

type CrTarget = Extract<FactoryTabTarget, { kind: "change_request" }>;

/** CRA-FR-WMAS: a key press in a text field is the field's. */
function inTextField(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  return target.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName);
}

export function ChangeRequestTab({ target }: { target: CrTarget }) {
  const subject = target.itemId;
  const tabId = factoryTabId(target);
  const state = useFactoryLoad("factory_state", api.getFactoryState, { enabled: true, events: ["factory"] });
  const plan = useFactoryLoad("factory_plan", loadFactoryPlan, { enabled: true, events: ["factory"] });
  const integrations = useFactoryLoad("stage_integrations", api.getProjectAgenticStageIntegrations, { enabled: true });
  const config = useFactoryLoad("project_config", api.loadProjectConfig, { enabled: true });
  const revision = state.data?.planRevision ?? "";
  const loadOverlaps = useCallback(() => api.previewQueueChange([]), []);
  const preview = useFactoryLoad("cr_overlaps", loadOverlaps, { enabled: revision !== "", key: revision });
  const agents = useProjectAgents();
  const column = factoryColumn(`change-request:${subject}`);
  // FFL-FR-OOPM / FFL-FR-GXXV: the split and the hidden state are kept per surface kind.
  const split = useDiscussionSplit(factoryKindColumn("change_request"));
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [edgeNotice, setEdgeNotice] = useState<string | null>(null);
  const [refusal, setRefusal] = useState<string | null>(null);
  const [focus, setFocus] = useState(0);
  const [seed, setSeed] = useState<{ text: string; nonce: number } | null>(null);
  // CRA-FR-HCKK: the task whose link dialog is open, or null.
  const [linkFor, setLinkFor] = useState<string | null>(null);
  const linkButton = useRef<HTMLButtonElement>(null);

  const tasks = useMemo(
    () => (state.data ? tasksOf(state.data, plan.data, subject) : []),
    [state.data, plan.data, subject],
  );
  const labels = useMemo(() => (state.data ? taskLabels(state.data, plan.data) : new Map<string, string>()), [state.data, plan.data]);
  const titles = useCrTitles(tasks);
  const rowTitle = (id: string) => titles.get(id) ?? plan.data?.byId.get(id)?.name ?? id;
  const ids = useMemo(() => tasks.map((t) => t.itemId), [tasks]);
  const edges = useMemo(() => edgesAmong(plan.data, ids), [plan.data, ids]);
  const proposed = useMemo(() => (state.data ? proposedAmong(state.data, ids, edges) : []), [state.data, ids, edges]);
  const overlaps = useMemo(
    () => overlapsAmong(preview.data?.overlaps ?? [], ids, edges, state.data?.order ?? []),
    [preview.data, ids, edges, state.data],
  );

  // CRA-FR-TSGD: an open that names a change request selects it, also in an open tab.
  const version = useTabViewVersion();
  useEffect(() => {
    const wanted = takeTabView(tabId);
    if (wanted) setSelectedId(wanted);
  }, [tabId, version]);
  useEffect(() => {
    if (tasks.length === 0) return;
    if (selectedId && tasks.some((t) => t.itemId === selectedId)) return;
    setSelectedId(tasks.find(waitsForApproval)?.itemId ?? tasks[0].itemId);
  }, [tasks, selectedId]);
  useEffect(() => setRefusal(null), [selectedId]);

  // CRA-FR-QZWS: the label is the feature's citation and name.
  const subjectItem = state.data?.items.find((i) => i.itemId === subject) ?? null;
  const head = { cite: subjectItem?.hld[0] ?? "", name: plan.data?.byId.get(subject)?.name ?? subject };
  const label = `${head.cite} ${head.name}`.trim();
  useEffect(() => {
    if (plan.data) relabelFactoryTab(target, label);
  }, [target, label, plan.data]);

  const selected = tasks.find((t) => t.itemId === selectedId) ?? null;
  const planner = nicknameOf(agents, state.data?.roles.planning ?? null) ?? "planner";
  const discussionTarget = useMemo<FactoryDiscussionTarget>(
    () => ({ kind: "factory", surface: "change_request", subject }),
    [subject],
  );

  const showDiscussion = () => {
    if (split.view.hidden) split.toggleDiscussion();
    setFocus((n) => n + 1);
  };

  // CRA-FR-WGYA / CRA-FR-NZCT / CRA-FR-TENW / CRA-FR-XXEZ.
  const applyEdges = async (list: Edge[], what: "accept" | "accept_all" | "add", revision?: string) => {
    if (!state.data || list.length === 0) return;
    setBusy(true);
    setEdgeNotice(null);
    const fields = { decision: what, edges: list.map((e) => `${e.from}>${e.to}`).join(",") };
    try {
      await api.applyQueueChange(
        list.map((e) => ({ kind: "add_edge" as const, from: e.from, to: e.to })),
        // FOR-FR-UTFO: an added edge is decided on the revision of its preview.
        revision ?? state.data.planRevision,
      );
      logInfo(["frontend"], "change request edges applied", { ...fields, outcome: "applied" });
      showFactoryDone(list.length === 1 ? "Edge added" : `${list.length} edges added`);
    } catch (e) {
      const code = factoryErrorCode(e);
      logWarn(["frontend"], "change request edges refused", { ...fields, outcome: code });
      if (code === "stale_plan") setEdgeNotice(STALE_PLAN);
      else showFactoryRefusal("Edge not added", e);
    } finally {
      setBusy(false);
      state.refresh();
      plan.refresh();
    }
  };

  // CRA-FR-FNIK / CRA-FR-BMYQ.
  const approve = async () => {
    if (!selected || !state.data || busy) return;
    setBusy(true);
    setRefusal(null);
    try {
      await api.approveFactoryItem(selected.itemId, state.data.planRevision);
      logInfo(["frontend"], "change request approved", { itemId: selected.itemId, outcome: "approved" });
      showFactoryDone("Change request approved");
      const next = nextToApprove(tasks, selected.itemId);
      if (next) setSelectedId(next);
    } catch (e) {
      logWarn(["frontend"], "change request approval refused", { itemId: selected.itemId, outcome: factoryErrorCode(e) });
      setRefusal(approvalRefusal(e));
    } finally {
      setBusy(false);
      state.refresh();
    }
  };

  // CRA-FR-MBBV.
  const reject = async () => {
    if (!selected) return;
    if (selected.approval === "approved") {
      setBusy(true);
      try {
        await api.revokeFactoryApproval(selected.itemId);
        logInfo(["frontend"], "change request approval revoked", { itemId: selected.itemId, outcome: "revoked" });
        showFactoryDone("Approval revoked");
      } catch (e) {
        logWarn(["frontend"], "change request revoke refused", { itemId: selected.itemId, outcome: factoryErrorCode(e) });
        showFactoryRefusal("Approval not revoked", e);
      } finally {
        setBusy(false);
        state.refresh();
      }
      return;
    }
    setSeed((s) => ({ text: `> ${rowTitle(selected.itemId)}\n\n`, nonce: (s?.nonce ?? 0) + 1 }));
    showDiscussion();
  };

  // CRA-FR-WMAS.
  const onKeyDown = (e: KeyboardEvent) => {
    if (inTextField(e.target) || e.metaKey || e.ctrlKey || e.altKey) return;
    const at = tasks.findIndex((t) => t.itemId === selectedId);
    const key = e.key.toLowerCase();
    if (key === "j" && at < tasks.length - 1) setSelectedId(tasks[at + 1].itemId);
    else if (key === "k" && at > 0) setSelectedId(tasks[at - 1].itemId);
    else if (key === "a" && selected && waitsForApproval(selected)) void approve();
    else return;
    e.preventDefault();
  };

  if (!state.data) {
    return (
      <p className="rmp-note" role="status">
        {state.error ?? "Reading the change requests…"}
      </p>
    );
  }

  const selectedLabel = selected ? labels.get(selected.itemId) ?? selected.itemId : null;
  return (
    <div className="rmp-tab fac-cr" data-testid="change-request-tab">
      <div className="editor__toolbar rmp-tab__toolbar">
        <div className="editor__band-surface" />
        <div className="editor__actions">
          <SplitControls
            ratio={split.view.ratio}
            hidden={split.view.hidden}
            onRatioChange={split.setRatio}
            onToggle={split.toggleDiscussion}
            toggleTestId="cra-discussion-toggle"
          />
        </div>
      </div>
      <div className="fac-cr__body">
        <CrList
          head={head}
          tasks={tasks}
          labels={labels}
          titles={new Map(tasks.map((t) => [t.itemId, rowTitle(t.itemId)]))}
          selectedId={selectedId}
          edges={edges}
          proposed={proposed}
          overlaps={overlaps}
          busy={busy}
          planRevision={revision}
          notice={edgeNotice}
          onSelect={setSelectedId}
          onApply={(list, what, at) => void applyEdges(list, what, at)}
          onKeyDown={onKeyDown}
        />
        <div
          className="dds-split rmp-tab__split"
          ref={split.splitRef}
          style={{ gridTemplateColumns: split.view.hidden ? "1fr" : gridTemplate(split.view.ratio) }}
          data-discussion={split.view.hidden ? "hidden" : "shown"}
        >
          <div className="rmp-tab__doc fac-cr__column" onKeyDown={onKeyDown} tabIndex={-1}>
            <div className="fac-cr__scroll">
              {selected ? (
                <>
                  <CrDocument
                    item={selected}
                    fallbackTitle={rowTitle(selected.itemId)}
                    emptyActions={
                      <>
                        <button
                          ref={linkButton}
                          type="button"
                          className="btn btn--default btn--sm"
                          onClick={() => setLinkFor(selected.itemId)}
                        >
                          Link change request…
                        </button>
                        <button type="button" className="btn btn--ghost btn--sm" onClick={showDiscussion}>
                          Discuss with @{planner}
                        </button>
                      </>
                    }
                  />
                  <ProfileBlock
                    item={selected}
                    integrations={integrations.data}
                    areas={plan.data?.byId.get(selected.itemId)?.footprint ?? []}
                    passBudget={config.data?.graduationPassBudget ?? null}
                  />
                </>
              ) : (
                <p className="rmp-note">This feature has no task yet.</p>
              )}
            </div>
            <footer className="modal__actions fac-cr__bar" data-testid="cra-decision-bar">
              <p className="fac-cr__bar-line">{SCOPE_LINE}</p>
              {refusal && (
                <p className="fac-cr__refusal" role="alert" data-testid="cra-refusal">
                  {refusal}
                </p>
              )}
              <button type="button" className="btn btn--ghost btn--sm" onClick={showDiscussion}>
                Discuss with @{planner}
              </button>
              <button type="button" className="btn btn--ghost btn--sm" disabled={!selected || busy} onClick={() => void reject()}>
                Reject
              </button>
              {selected?.changeRequest && (
                <button
                  type="button"
                  className="btn btn--primary btn--sm"
                  disabled={busy || !waitsForApproval(selected)}
                  onClick={() => void approve()}
                >
                  Approve change request
                </button>
              )}
            </footer>
          </div>
          <Splitter ratio={split.view.ratio} onChange={split.setRatio} boundsRef={split.splitRef} hidden={split.view.hidden} />
          <FactoryFloorColumn
            target={discussionTarget}
            column={column}
            selection={{
              ...(selected ? { itemId: selected.itemId } : {}),
              ...(subjectItem?.hld[0] ? { featureId: subjectItem.hld[0] } : {}),
            }}
            fallbackSees={[
              ...(selected && selectedLabel ? [{ kind: "item", label: citation(selected, selectedLabel), ref: selected.itemId }] : []),
              { kind: "feature", label: `${label} · ${tasks.length} CRs`, ref: subject },
              { kind: "edges", label: "edges", ref: null },
              ...overlaps
                .filter((o) => selected && (o.a === selected.itemId || o.b === selected.itemId))
                .map((o) => ({ kind: "overlap", label: `overlap ${labels.get(o.a === selected?.itemId ? o.b : o.a) ?? ""}`, ref: null })),
              { kind: "isolation", label: "no source code", ref: null },
            ]}
            hidden={split.view.hidden}
            focusSignal={focus}
            noun="change request"
            ownerLabel="Change request"
            subject={selectedLabel ?? "the change requests"}
            testId="cra-discussion"
            seed={seed}
          />
        </div>
      </div>
      {/* CRA-FR-HCKK: outside the document column, so its keys are not the keys of CRA-FR-WMAS. */}
      {linkFor !== null && (
        <LinkChangeRequestDialog
          itemId={linkFor}
          itemLabel={labels.get(linkFor) ?? linkFor}
          onClose={() => setLinkFor(null)}
          onLinked={() => {
            state.refresh();
            plan.refresh();
          }}
          returnFocus={linkButton.current}
        />
      )}
    </div>
  );
}
