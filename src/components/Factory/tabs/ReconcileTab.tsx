/**
 * The Reconcile tab (`RCT-reconcile-tab.md`): the findings rail, the detail of
 * the selected finding, and the docked Factory discussion of the surface
 * `reconcile` (RCT-FR-WHAH). HLD hunks are decided on the terms of
 * `PCR-prompt-change-review.md`. Nothing here blocks work or pauses the
 * Factory: the tab only informs and proposes.
 */
import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";

import * as api from "../../../api";
import { logInfo, logWarn } from "../../../logging";
import { useProjectAgents } from "../../../state/agentRegistry";
import { factoryColumn, factoryKindColumn, setColumnHidden } from "../../../state/discussionColumn";
import { loadFactoryPlan } from "../../../state/factoryPlan";
import type { FactoryDiscussionTarget, ReconcileFinding } from "../../../types";
import { Splitter, useDiscussionSplit } from "../../DraftDiscussion";
import type { HunkOpening } from "../../DraftDiscussion/OpenDiscussion";
import { SplitControls } from "../../DraftDiscussion/SplitControls";
import { gridTemplate } from "../../DraftDiscussion/ratio";
import { nicknameOf } from "../../Editor/hld/useHldEditor";
import { FactoryFloorColumn } from "../floor/FactoryFloorColumn";
import { useFactoryLoad } from "../useFactoryLoad";
import { ReconcileDetail } from "./ReconcileDetail";
import { addToHldRequest, agentLine, AGREE_LINE, BADGES, findingRef, findingSummary, inSyncLine, inTextField, railHeader } from "./rctModel";
import { taskLabels } from "./tabModel";
import { useHldHunk } from "./useHldHunk";
import { useReconcile } from "./useReconcile";

const TARGET: FactoryDiscussionTarget = { kind: "factory", surface: "reconcile", subject: null };

/** The DOM id of the option of one finding, for `aria-activedescendant`. */
const optionId = (findingId: string) => `rct-option-${findingId.replace(/[^\w-]/g, "_")}`;

export function ReconcileTab() {
  const reconcile = useReconcile();
  const state = useFactoryLoad("factory_state", api.getFactoryState, { enabled: true, events: ["factory"] });
  const plan = useFactoryLoad("factory_plan", loadFactoryPlan, { enabled: true, events: ["factory"] });
  const index = useFactoryLoad("hld_index", api.loadHldIndex, { enabled: true, events: ["hld"] });
  const agents = useProjectAgents();
  const column = factoryColumn("reconcile");
  // FFL-FR-OOPM / FFL-FR-GXXV: the split and the hidden state are kept per surface kind.
  const split = useDiscussionSplit(factoryKindColumn("reconcile"));
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [opening, setOpening] = useState<HunkOpening | null>(null);
  const [post, setPost] = useState<{ text: string; nonce: number } | null>(null);
  // RCT-FR-RWLK: one request at a time; a second press while it posts sends nothing.
  const [posting, setPosting] = useState(false);
  const postNonce = useRef(0);
  const [focus, setFocus] = useState(0);

  const findings = useMemo(() => reconcile.findings ?? [], [reconcile.findings]);
  useEffect(() => {
    if (findings.length === 0) return;
    if (selectedId && findings.some((f) => f.id === selectedId)) return;
    setSelectedId(findings[0].id);
  }, [findings, selectedId]);
  const selected = findings.find((f) => f.id === selectedId) ?? null;
  const hunk = useHldHunk(selected, agents);

  const labels = useMemo(() => (state.data ? taskLabels(state.data, plan.data) : new Map<string, string>()), [state.data, plan.data]);
  const label = (id: string) => {
    const short = labels.get(id);
    return short && short !== id ? short : (plan.data?.byId.get(id)?.name ?? id);
  };
  const nickname = nicknameOf(agents, state.data?.roles.reconcile ?? null);
  const capability = useMemo(() => {
    const id = selected?.featureId;
    if (!id) return null;
    for (const file of index.data?.files ?? []) {
      const feature = file.features.find((f) => f.id === id);
      if (feature) return feature.capability;
    }
    return null;
  }, [index.data, selected]);

  const showColumn = () => {
    if (split.view.hidden) setColumnHidden(factoryKindColumn("reconcile"), false);
    setFocus((n) => n + 1);
  };

  // RCT-FR-QNMB: a new hunk discussion in the docked column, on the terms of PCR-FR-HDMC.
  const discuss = () => {
    const h = hunk.hunks?.hunks[hunk.current];
    const ref = selected?.proposalRef;
    if (!h || !ref) return;
    setOpening({
      reference: { kind: "proposalHunk", proposalId: ref.proposalId, hunkId: h.id, artifactId: ref.path, path: ref.path },
      position: hunk.current + 1,
      total: hunk.hunks?.hunks.length ?? 1,
    });
    showColumn();
  };

  // RCT-FR-RWLK: the request names the item; nothing is written to the HLD.
  const addToHld = () => {
    if (!selected || posting) return;
    logInfo(["frontend"], "reconcile add to HLD requested", { findingId: selected.id });
    setPosting(true);
    postNonce.current += 1;
    setPost({ text: addToHldRequest(selected.itemIds.map(label)), nonce: postNonce.current });
    showColumn();
  };
  // The post is taken once: a column that mounts again does not post it again.
  const posted = () => {
    setPosting(false);
    setPost(null);
  };

  // RCT-FR-VAAP: the keys act in the rail and in the detail, not in the docked column.
  const onKeyDown = (e: KeyboardEvent) => {
    if (inTextField(e.target) || e.metaKey || e.ctrlKey || e.altKey) return;
    const at = findings.findIndex((f) => f.id === selectedId);
    const key = e.key.toLowerCase();
    // A decided hunk, or an accept whose comment is owed (PCR-FR-15), takes no key.
    const isHunk = selected?.kind === "hld_hunk" && !hunk.busy && !hunk.owed && hunk.undecided;
    if (key === "j" && at < findings.length - 1) setSelectedId(findings[at + 1].id);
    else if (key === "k" && at > 0) setSelectedId(findings[at - 1].id);
    else if (key === "a" && isHunk) void hunk.accept();
    else if (key === "r" && isHunk) void hunk.reject();
    else if (key === "d" && isHunk) discuss();
    else return;
    e.preventDefault();
  };

  const rail = (
    <aside className="fac-rct__rail" aria-label="Findings" data-testid="rct-rail" onKeyDown={onKeyDown}>
      <p className="fac-rct__rail-head">
        {railHeader(findings)}
        {reconcile.running && (
          <span className="fac-rct__live" data-testid="rct-running">
            <span className="fac-rct__dot" aria-hidden="true" /> reconciling
          </span>
        )}
      </p>
      {inSyncLine(reconcile.inSync) && (
        <p className="fac-rct__note" data-testid="rct-in-sync">
          {inSyncLine(reconcile.inSync)}
        </p>
      )}
      {reconcile.error && !reconcile.findings && (
        <p className="fac-rct__note" role="alert">
          {reconcile.error}
        </p>
      )}
      {reconcile.findings && findings.length === 0 ? (
        <div className="fac-rct__empty" data-testid="rct-empty">
          <p className="fac-rct__note">{AGREE_LINE}</p>
          <button type="button" className="btn btn--sm" disabled={reconcile.busy || reconcile.running} onClick={() => void reconcile.start()}>
            Reconcile now
          </button>
        </div>
      ) : (
        // RCT-FR-VAAP: one list box that holds the focus; the selected row is its active descendant.
        <ul
          className="fac-rct__list"
          role="listbox"
          aria-label="Findings"
          tabIndex={0}
          aria-activedescendant={selected ? optionId(selected.id) : undefined}
          data-testid="rct-list"
        >
          {findings.map((f: ReconcileFinding) => (
            <li
              key={f.id}
              id={optionId(f.id)}
              role="option"
              aria-selected={f.id === selectedId}
              className="fac-rct__row"
              data-testid={`rct-finding-${f.id}`}
              onClick={() => setSelectedId(f.id)}
            >
              <span className={`badge badge--${BADGES[f.kind].tone}`}>{BADGES[f.kind].words}</span>
              <span className="fac-rct__ref">{findingRef(f)}</span>
              <span className="fac-rct__summary">{findingSummary(f, label)}</span>
            </li>
          ))}
        </ul>
      )}
      <p className="fac-rct__agent" data-testid="rct-agent-line">
        {agentLine(nickname)}
      </p>
    </aside>
  );

  return (
    <div className="rmp-tab fac-rct" data-testid="reconcile-tab">
      <div className="editor__toolbar rmp-tab__toolbar">
        <div className="editor__band-surface fac-mgd__band">
          <span className="chip-type" data-testid="rct-chip">
            HLD
          </span>
          <button
            type="button"
            className="btn btn--ghost btn--sm"
            disabled={reconcile.busy || reconcile.running}
            onClick={() => void reconcile.start()}
            data-testid="rct-start"
          >
            Reconcile now
          </button>
        </div>
        <div className="editor__actions">
          <SplitControls
            ratio={split.view.ratio}
            hidden={split.view.hidden}
            onRatioChange={split.setRatio}
            onToggle={split.toggleDiscussion}
            toggleTestId="rct-discussion-toggle"
          />
        </div>
      </div>
      <div className="fac-cr__body">
        {rail}
        <div
          className="dds-split rmp-tab__split"
          ref={split.splitRef}
          style={{ gridTemplateColumns: split.view.hidden ? "1fr" : gridTemplate(split.view.ratio) }}
          data-discussion={split.view.hidden ? "hidden" : "shown"}
        >
          <div className="rmp-tab__doc fac-rct__doc" tabIndex={-1} onKeyDown={onKeyDown} data-testid="rct-doc">
            {selected ? (
              <ReconcileDetail
                finding={selected}
                hunk={hunk}
                items={state.data?.items ?? []}
                label={label}
                capability={capability}
                busy={reconcile.busy || hunk.busy}
                posting={posting}
                onDiscuss={discuss}
                onAddToHld={addToHld}
                onDismiss={() => void reconcile.dismiss(selected)}
              />
            ) : (
              <p className="rmp-note">{reconcile.findings ? AGREE_LINE : "Reading the findings…"}</p>
            )}
          </div>
          <Splitter ratio={split.view.ratio} onChange={split.setRatio} boundsRef={split.splitRef} hidden={split.view.hidden} />
          <FactoryFloorColumn
            target={TARGET}
            column={column}
            selection={{ ...(selected ? { findingId: selected.id } : {}), ...(selected?.featureId ? { featureId: selected.featureId } : {}) }}
            fallbackSees={[
              ...(selected ? [{ kind: "finding", label: `finding ${findingRef(selected)}`, ref: null }] : []),
              { kind: "evidence", label: "commit · proof", ref: null },
              { kind: "hld", label: "HLD", ref: selected?.featureId ?? null },
              { kind: "isolation", label: "no source code", ref: null },
            ]}
            hidden={split.view.hidden}
            focusSignal={focus}
            noun="finding"
            ownerLabel="Reconcile"
            subject={selected ? "this finding" : "the HLD"}
            testId="rct-discussion"
            post={post}
            onPosted={posted}
            openingHunk={opening}
            onCancelHunk={() => setOpening(null)}
            onOpened={() => {
              const ref = opening?.reference;
              setOpening(null);
              if (!ref || ref.kind !== "proposalHunk") return;
              // PCR-FR-HDMC: the hunk is held for its discussion.
              void api.setPromptChangeHunkDiscussing(ref.proposalId, ref.hunkId, true).catch(() =>
                logWarn(["frontend"], "reconcile hunk not held for discussion", { proposalId: ref.proposalId }),
              );
            }}
          />
        </div>
      </div>
    </div>
  );
}
