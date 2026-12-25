/**
 * The change request tab (`CRA-change-request-approval.md`): the change
 * requests of one feature in one list, the edges and the overlaps between them,
 * the text of the selected change request with its agents, and the decision
 * bar where the author approves it. The docked Factory discussion of the
 * surface `change_request` stands at the trailing side. A change request with no
 * task yet has a row of its own (CRA-FR-RCBB, CRA-FR-DBOX), and one action
 * creates the tasks of the whole set (CRA-FR-RFPI, CRA-FR-KQLN).
 */
import { useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";

import * as api from "../../../api";
import { logInfo, logWarn } from "../../../logging";
import { useProjectAgents } from "../../../state/agentRegistry";
import { openGo } from "../../../state/batchDecision";
import { factoryColumn, factoryKindColumn } from "../../../state/discussionColumn";
import { factoryErrorCode } from "../../../state/factoryErrors";
import { loadFactoryPlan } from "../../../state/factoryPlan";
import { takeTabView, useTabViewVersion } from "../../../state/factoryTabRequests";
import { factoryTabId, openFeaturePlanning, relabelFactoryTab } from "../../../state/factoryTabs";
import { showFactoryDone, showFactoryRefusal, showStatusNotSet } from "../../../state/factoryToasts";
import type { FactoryDiscussionTarget, FactoryTabTarget } from "../../../types";
import type { ApprovalAnswer, FeatureTasksAnswer } from "../../../types/factory";
import { Splitter, useDiscussionSplit } from "../../DraftDiscussion";
import { SplitControls } from "../../DraftDiscussion/SplitControls";
import { gridTemplate } from "../../DraftDiscussion/ratio";
import { MapPlanReviewLayer } from "../../MapPlanProposal";
import { nicknameOf } from "../../Editor/hld/useHldEditor";
import { CoverageCard, useFeatureCoverage } from "../taskCoverage/CoverageCard";
import { coverageRequest } from "../taskCoverage/coverageModel";
import { useFactoryLoad } from "../useFactoryLoad";
import {
  approvalRefusal,
  createTasksLabel,
  draftOfRowId,
  nextToApprove,
  planRequest,
  SCOPE_LINE,
  STALE_PLAN,
  unpublishedRowId,
  waitsForApproval,
} from "./craModel";
import { needsStart } from "../queueModel";
import { CrDocument, ProfileBlock } from "./CrDocument";
import { CreateTasksDialog } from "./CreateTasksDialog";
import { CrList } from "./CrList";
import { LinkChangeRequestDialog } from "./LinkChangeRequestDialog";
import { FactoryFloorColumn } from "../floor/FactoryFloorColumn";
import { useCrTitles, useDraftNames } from "./useCrTitles";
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
  const coverage = useFeatureCoverage(subject);
  const column = factoryColumn(`change-request:${subject}`);
  // FFL-FR-OOPM / FFL-FR-GXXV: the split and the hidden state are kept per surface kind.
  const split = useDiscussionSplit(factoryKindColumn("change_request"));
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [edgeNotice, setEdgeNotice] = useState<string | null>(null);
  const [refusal, setRefusal] = useState<string | null>(null);
  // CRA-FR-BMYQ / CRA-FR-KQLN: a selection of the author clears the refusal. A
  // selection that moves because the refused row went keeps it, so the author
  // reads why.
  const choose = useCallback((id: string) => {
    setRefusal(null);
    setSelectedId(id);
  }, []);
  const [focus, setFocus] = useState(0);
  const [seed, setSeed] = useState<{ text: string; nonce: number } | null>(null);
  // CRA-FR-HCKK: the task whose link dialog is open, or null.
  const [linkFor, setLinkFor] = useState<string | null>(null);
  const linkButton = useRef<HTMLButtonElement>(null);
  // CRA-FR-RFPI: the button that opened the create dialog, while it is open.
  const [creating, setCreating] = useState<HTMLButtonElement | null>(null);
  // WebKit does not focus a clicked button, so the tab root holds the focus after
  // a click in the dialog. The button takes it back once the dialog is gone.
  const returnTo = useRef<HTMLButtonElement | null>(null);
  useEffect(() => {
    if (creating) return;
    returnTo.current?.focus();
    returnTo.current = null;
  }, [creating]);

  const tasks = useMemo(
    () => (state.data ? tasksOf(state.data, plan.data, subject) : []),
    [state.data, plan.data, subject],
  );
  const labels = useMemo(() => (state.data ? taskLabels(state.data, plan.data) : new Map<string, string>()), [state.data, plan.data]);
  const titles = useCrTitles(tasks);
  // CRA-FR-RCBB: the change requests of the feature whose tasks are not all created.
  const pending = useMemo(
    () => (state.data?.unpublished ?? []).filter((u) => u.featureId === subject),
    [state.data, subject],
  );
  const pendingIds = useMemo(() => pending.map((u) => u.draftId), [pending]);
  // FOR-FR-HJIP: an order can also name a change request of another feature that has no task yet.
  const openDrafts = useMemo(() => (state.data?.unpublished ?? []).map((u) => u.draftId), [state.data]);
  const draftNames = useDraftNames(openDrafts);
  // One that has a task already shows as the row of that task.
  const unpublishedIds = useMemo(() => pending.filter((u) => u.itemId === null).map((u) => u.draftId), [pending]);
  const rowIds = useMemo(
    () => [...tasks.map((t) => t.itemId), ...unpublishedIds.map(unpublishedRowId)],
    [tasks, unpublishedIds],
  );
  const rowTitle = (id: string) => titles.get(id) ?? plan.data?.byId.get(id)?.name ?? id;
  const draftTitle = (draftId: string) => draftNames.get(draftId) ?? draftId;
  const nameOf = (id: string) => (openDrafts.includes(id) ? draftTitle(id) : rowTitle(id));
  const unpublished = pending
    .filter((u) => u.itemId === null)
    .map((u) => ({
      draftId: u.draftId,
      title: draftTitle(u.draftId),
      after: u.after.filter((id) => openDrafts.includes(id) || plan.data?.byId.has(id)).map(nameOf),
    }));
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
    if (wanted) choose(wanted);
  }, [tabId, version]);
  // CRA-FR-KQLN: the first new task, until the state holds it.
  const published = useRef<string | null>(null);
  useEffect(() => {
    // The task rows come from the plan, so no default is chosen before it is read:
    // a default from the unpublished rows alone would replace the row an open named.
    if (!plan.data || rowIds.length === 0) return;
    if (selectedId && rowIds.includes(selectedId)) {
      if (selectedId === published.current) {
        published.current = null;
        // The button that had the focus is gone, so the focus goes to the new task row.
        document.querySelector<HTMLElement>(`[data-testid="cra-row-${selectedId}"]`)?.focus();
      }
      return;
    }
    if (selectedId && selectedId === published.current) return;
    setSelectedId(tasks.find(waitsForApproval)?.itemId ?? rowIds[0]);
  }, [plan.data, tasks, rowIds, selectedId]);

  // CRA-FR-QZWS: the label is the feature's citation and name.
  const subjectItem = state.data?.items.find((i) => i.itemId === subject) ?? null;
  const head = { cite: subjectItem?.hld[0] ?? "", name: plan.data?.byId.get(subject)?.name ?? subject };
  const label = `${head.cite} ${head.name}`.trim();
  useEffect(() => {
    if (plan.data) relabelFactoryTab(target, label);
  }, [target, label, plan.data]);

  const selected = tasks.find((t) => t.itemId === selectedId) ?? null;
  // CRA-FR-DBOX: the draft of the selected unpublished change request.
  const selectedDraft = draftOfRowId(selectedId);
  const planner = nicknameOf(agents, state.data?.roles.planning ?? null) ?? "planner";
  const discussionTarget = useMemo<FactoryDiscussionTarget>(
    () => ({ kind: "factory", surface: "change_request", subject }),
    [subject],
  );

  /** CRA-FR-JPVI, TCC-FR-GLYR: put a request in the empty composer of the feature, and send nothing. */
  const askPlanner = (text: string) => {
    if (split.view.hidden) split.toggleDiscussion();
    void openFeaturePlanning(subject, text);
  };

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

  // CRA-FR-GJSP: the same operation again, for the item that it was made on.
  const retrying = useRef(false);
  const statusAgain = async ({ itemId, approval }: ApprovalAnswer) => {
    // The link of the toast stays after a press, so a second press sends nothing.
    if (retrying.current) return;
    retrying.current = true;
    try {
      const answer =
        approval === "approved"
          ? await api.approveFactoryItem(itemId, (await api.getFactoryState()).planRevision)
          : await api.revokeFactoryApproval(itemId);
      if (!showStatusNotSet(answer, () => void statusAgain(answer))) {
        showFactoryDone(approval === "approved" ? "Change request approved" : "Approval revoked");
      }
    } catch (e) {
      logWarn(["frontend"], "change request status retry refused", { itemId, outcome: factoryErrorCode(e) });
      showFactoryRefusal("Status not set on GitHub", e);
    } finally {
      retrying.current = false;
      state.refresh();
    }
  };

  // CRA-FR-FNIK / CRA-FR-BMYQ.
  const approve = async () => {
    if (!selected || !state.data || busy) return;
    setBusy(true);
    setRefusal(null);
    try {
      const answer = await api.approveFactoryItem(selected.itemId, state.data.planRevision);
      logInfo(["frontend"], "change request approved", { itemId: selected.itemId, outcome: "approved" });
      if (!showStatusNotSet(answer, () => void statusAgain(answer))) showFactoryDone("Change request approved");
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
        const answer = await api.revokeFactoryApproval(selected.itemId);
        logInfo(["frontend"], "change request approval revoked", { itemId: selected.itemId, outcome: "revoked" });
        if (!showStatusNotSet(answer, () => void statusAgain(answer))) showFactoryDone("Approval revoked");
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

  // CRA-FR-GJSP: GitHub did not take a status of the new tasks. A press approves each of them again.
  const approveAgain = async (itemIds: string[]) => {
    if (retrying.current) return;
    retrying.current = true;
    try {
      let last: ApprovalAnswer | null = null;
      for (const itemId of itemIds) {
        const answer = await api.approveFactoryItem(itemId, (await api.getFactoryState()).planRevision);
        if (!last?.statusError) last = answer;
      }
      if (last && !showStatusNotSet(last, () => void approveAgain(itemIds))) showFactoryDone("Tasks approved");
    } catch (e) {
      logWarn(["frontend"], "feature tasks status retry refused", { featureId: subject, outcome: factoryErrorCode(e) });
      showFactoryRefusal("Status not set on GitHub", e);
    } finally {
      retrying.current = false;
      state.refresh();
    }
  };

  // CRA-FR-KQLN: the whole action ended.
  const created = (answer: FeatureTasksAnswer, approved: boolean) => {
    const ids = answer.tasks.map((t) => t.itemId).filter((id): id is string => id !== null);
    setCreating(null);
    const count = ids.length === 1 ? "1 task created" : `${ids.length} tasks created`;
    if (answer.statusError) {
      const { statusError } = answer;
      const task = { itemId: ids[0] ?? subject, approval: "approved", statusError } as ApprovalAnswer;
      showStatusNotSet(task, () => void approveAgain([subject, ...ids]));
    } else {
      showFactoryDone(count, approved ? "They are approved and in the work queue." : "Approve them to start the work.");
    }
    if (ids[0]) {
      published.current = ids[0];
      choose(ids[0]);
    }
    state.refresh();
    plan.refresh();
  };

  // CRA-FR-WMAS.
  const onKeyDown = (e: KeyboardEvent) => {
    if (inTextField(e.target) || e.metaKey || e.ctrlKey || e.altKey) return;
    const at = selectedId === null ? -1 : rowIds.indexOf(selectedId);
    const key = e.key.toLowerCase();
    if (key === "j" && at < rowIds.length - 1) choose(rowIds[at + 1]);
    else if (key === "k" && at > 0) choose(rowIds[at - 1]);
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
          unpublished={unpublished}
          create={
            pending.length === 0
              ? null
              : { label: createTasksLabel(pending.length, pending.some((u) => u.itemId !== null)), onOpen: setCreating }
          }
          onGo={
            subjectItem?.kind === "feature" &&
            subjectItem.status !== "shelved" &&
            (unpublished.length > 0 || tasks.some((t) => waitsForApproval(t) || needsStart(t)))
              ? () => openGo({ scope: { kind: "feature", itemId: subject }, name: head.name })
              : null
          }
          selectedId={selectedId}
          edges={edges}
          proposed={proposed}
          overlaps={overlaps}
          busy={busy}
          planRevision={revision}
          notice={edgeNotice}
          onSelect={choose}
          onApply={(list, what, at) => void applyEdges(list, what, at)}
          onKeyDown={onKeyDown}
          coverage={
            subjectItem?.kind === "feature" && (
              <CoverageCard
                featureId={subject}
                result={coverage}
                hasChangeRequests={rowIds.length > 0}
                agent={planner}
                onCheck={() => askPlanner(coverageRequest(head.name))}
              />
            )
          }
        />
        <div
          className="dds-split rmp-tab__split"
          ref={split.splitRef}
          style={{ gridTemplateColumns: split.view.hidden ? "1fr" : gridTemplate(split.view.ratio) }}
          data-discussion={split.view.hidden ? "hidden" : "shown"}
        >
          <div className="rmp-tab__doc fac-cr__column" onKeyDown={onKeyDown} tabIndex={-1}>
            <div className="fac-cr__scroll">
              {selectedDraft ? (
                <CrDocument
                  item={{ changeRequest: { kind: "draft", draftId: selectedDraft }, hld: subjectItem?.hld ?? [], approval: "proposed" }}
                  fallbackTitle={draftNames.get(selectedDraft) ?? selectedDraft}
                />
              ) : selected ? (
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
                plan.data && (
                  <div className="fac-cr__empty" data-testid="cra-nothing-planned">
                    <p className="fac-cr__empty-line">This feature has no change request yet.</p>
                    <p className="fac-cr__note">
                      Ask @{planner} for a proposal. You shape the change requests first, and create the tasks when you agree
                      with them.
                    </p>
                    <div className="fac-cr__empty-actions">
                      <button
                        type="button"
                        className="btn btn--primary btn--sm"
                        onClick={() => askPlanner(planRequest(head.name))}
                      >
                        Plan with @{planner}…
                      </button>
                    </div>
                  </div>
                )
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
              {!selectedDraft && (
                <button type="button" className="btn btn--ghost btn--sm" disabled={!selected || busy} onClick={() => void reject()}>
                  Reject
                </button>
              )}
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
            {/* CRA-FR-ZDRY: the review sheet of a plan proposal shows over the document column. */}
            <MapPlanReviewLayer placement="tab" />
          </div>
          <Splitter ratio={split.view.ratio} onChange={split.setRatio} boundsRef={split.splitRef} hidden={split.view.hidden} />
          <FactoryFloorColumn
            target={discussionTarget}
            column={column}
            selection={{
              ...(selected ? { itemId: selected.itemId } : {}),
              ...(selectedDraft ? { draftId: selectedDraft } : {}),
              ...(subjectItem?.hld[0] ? { featureId: subjectItem.hld[0] } : {}),
            }}
            fallbackSees={[
              ...(selected && selectedLabel ? [{ kind: "item", label: citation(selected, selectedLabel), ref: selected.itemId }] : []),
              { kind: "feature", label: `${label} · ${tasks.length} CRs`, ref: subject },
              ...(selectedDraft ? [{ kind: "change_request", label: draftTitle(selectedDraft), ref: selectedDraft }] : []),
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
            subject={selectedLabel ?? (selectedDraft ? draftTitle(selectedDraft) : "the change requests")}
            testId="cra-discussion"
            seed={seed}
          />
        </div>
      </div>
      {creating && (
        <CreateTasksDialog
          featureId={subject}
          featureName={head.name}
          featureApproved={subjectItem?.approval === "approved"}
          startsAtOnce={subjectItem?.level === "next_gate" && state.data.paused === null}
          changes={pending.map((u) => ({
            ...u,
            title: draftTitle(u.draftId),
            outside: u.after
              .filter((id) => (plan.data?.byId.has(id) && !tasks.some((t) => t.itemId === id)) || (openDrafts.includes(id) && !pendingIds.includes(id)))
              .map((id) => ({ itemId: id, title: nameOf(id) })),
          }))}
          tasks={tasks
            .filter((t) => !["merged", "dropped"].includes(t.status) && !pending.some((u) => u.itemId === t.itemId))
            .map((t) => ({ itemId: t.itemId, title: rowTitle(t.itemId) }))}
          planRevision={revision}
          onClose={() => {
            returnTo.current = creating;
            setCreating(null);
          }}
          onChanged={() => {
            state.refresh();
            plan.refresh();
          }}
          onCreated={created}
          returnFocus={creating}
        />
      )}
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
