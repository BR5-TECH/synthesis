/**
 * The brief of the Factory Floor (`FFL-factory-floor.md` FFL-FR-VFDN to
 * FFL-FR-ACQY): the answer to "where are we?" before the author asks. It
 * renders what the core derived, and it is no comment of the thread.
 *
 * It asks for no decision. A row opens the place of its item, and the one
 * action of a next item opens the window where the author decides.
 */
import { useCallback, useEffect, useRef, useState } from "react";

import * as api from "../../../api";
import { onFactoryBriefChanged, onFactoryChanged, onFactoryInboxChanged, onHldIndexChanged, onMaintainerActionsChanged } from "../../../factoryEvents";
import { logDebug, logInfo, logWarn } from "../../../logging";
import { openBatchDecision, openGo } from "../../../state/batchDecision";
import { startVisit, visitStart } from "../../../state/briefVisit";
import { factoryErrorCode, factoryErrorMessage } from "../../../state/factoryErrors";
import type { FactoryPlan } from "../../../state/factoryPlan";
import { postAndOpen } from "../../../state/factoryPosts";
import { openHldFile, openRoadmapProposal, roadmapTarget, routeFactoryFromTab } from "../../../state/factoryTabs";
import { showFactoryRefusal } from "../../../state/factoryToasts";
import { planFeature } from "../../../state/planThis";
import type { FactoryState } from "../../../types";
import type { BriefNext, FactoryBrief as Brief, FocusProposal } from "../../../types/factoryBrief";
import type { MaintainerAction } from "../../../types/maintainer";
import { chipRoute, statusWord } from "../queueModel";
import { KIND_LOOK, inboxRoute } from "../inboxModel";
import { BriefPart, type BriefRow } from "./BriefPart";
import { FocusPart } from "./FocusPart";
import { MaintainerPart } from "./MaintainerPart";
import {
  goScopeOf,
  changeText,
  headline,
  instantOf,
  itemOf,
  outsideFeatures,
  outsideRequest,
  reminderRows,
  rootText,
  sinceOf,
  type ReminderRow,
  type SincePick,
} from "./briefModel";

export interface FactoryBriefProps {
  factory: FactoryState | null;
  plan: FactoryPlan | null;
  /** The short label of an item, for example `T2`. */
  label: (itemId: string) => string;
  /** FFL-FR-VFDN: only the headline shows. */
  folded: boolean;
  onFolded: (folded: boolean) => void;
  /** FFL-FR-AGJN: the author dismissed the line of the unset slots. */
  setupDismissed: boolean;
  onDismissSetup: () => void;
  nicknameOf: (agentId: string | null) => string | null;
  onOpenExternal: (url: string) => void;
  /** FFL-FR-NFED: the focus proposal that waits, for the card below its comment. */
  onFocusProposal: (proposal: FocusProposal | null) => void;
}

/** FFL-FR-OLMZ: a feature of the HLD opens in its HLD file. */
async function openHldFeature(featureId: string): Promise<void> {
  try {
    const index = await api.loadHldIndex();
    const file = index.files.find((f) => f.features.some((x) => x.id === featureId));
    if (file) openHldFile(file.path, { featureId });
  } catch (e) {
    showFactoryRefusal("The HLD feature did not open", e);
  }
}

const NEXT_ACTION: Readonly<Record<BriefNext["reason"], string>> = {
  start: "Start…",
  go: "Go…",
  plan: "Plan this",
};

export function FactoryBrief({
  factory,
  plan,
  label,
  folded,
  onFolded,
  setupDismissed,
  onDismissSetup,
  nicknameOf,
  onOpenExternal,
  onFocusProposal,
}: FactoryBriefProps) {
  const [brief, setBrief] = useState<Brief | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [pick, setPick] = useState<SincePick>("visit");
  /** FFL-FR-RNUD: the instant of the shown answer. */
  const readAt = useRef<string | null>(null);
  const seq = useRef(0);

  const markSeen = useCallback(async () => {
    if (readAt.current === null) return;
    try {
      await api.markFactoryBriefSeen(readAt.current);
      logDebug(["frontend"], "factory brief marked as read", {});
    } catch (e) {
      logWarn(["frontend"], "factory brief not marked", { code: factoryErrorCode(e) });
    }
  }, []);

  const load = useCallback(() => {
    const mine = ++seq.current;
    const at = new Date();
    Promise.resolve()
      .then(() => api.getFactoryBrief(sinceOf(pick, at) ?? visitStart()))
      .then(
        (next) => {
          if (mine !== seq.current) return;
          readAt.current = instantOf(at);
          setBrief(next);
          setError(null);
          if (pick === "visit") {
            startVisit(next.since);
            // The author sees this answer now, so the next visit counts from it.
            if (document.visibilityState === "visible") void markSeen();
          }
        },
        (e: unknown) => {
          if (mine !== seq.current) return;
          logWarn(["frontend"], "factory brief not read", { code: factoryErrorCode(e) });
          setError(factoryErrorMessage(e));
        },
      );
  }, [pick, markSeen]);

  useEffect(() => {
    load();
    return () => void (seq.current += 1);
  }, [load]);

  // FFL-FR-ACQY: the shown answer stays until the new one arrives.
  useEffect(() => {
    const pending = [onFactoryChanged, onFactoryInboxChanged, onFactoryBriefChanged, onHldIndexChanged, onMaintainerActionsChanged].map((on) => on(load));
    return () => pending.forEach((p) => void p.then((un) => un()).catch(() => {}));
  }, [load]);

  // FFL-FR-RNUD: the button ends the visit, so the brief counts from now.
  const endVisit = async () => {
    logInfo(["frontend"], "factory brief visit ended", {});
    await markSeen();
    startVisit(null);
    load();
  };

  const proposal = brief?.focusProposal ?? null;
  useEffect(() => onFocusProposal(proposal), [proposal, onFocusProposal]);

  const items = factory?.items ?? [];
  // FFL-FR-LFSD: two features can each hold a T1, so a row uses the name of the item.
  const named = (id: string) => plan?.byId.get(id)?.name ?? itemOf(items, id)?.name ?? label(id);
  // FFL-FR-LFSD: the surface of the status of the item, as its chip in the queue opens it.
  const openItem = (id: string) => {
    logDebug(["frontend"], "factory brief row opened", {});
    const item = itemOf(items, id);
    if (item && item.kind !== "feature") {
      routeFactoryFromTab(chipRoute({ itemId: id, label: label(id), name: named(id), word: statusWord(item, label), tone: null, item }));
    } else if (item) routeFactoryFromTab({ kind: "plan_feature", itemId: id });
    else routeFactoryFromTab({ kind: "plan_item", itemId: id });
  };
  // FBR-FR-BJEJ: the milestones, and the features that are not finished. A focus names no single task.
  const finished = new Set(items.filter((i) => i.status === "merged" || i.status === "dropped").map((i) => i.itemId));
  const choices = [...(plan?.byId.values() ?? [])].filter((i) => (i.kind === "milestone" || i.kind === "feature") && !finished.has(i.id));
  const act = (next: BriefNext) => {
    logInfo(["frontend"], "factory brief action", { reason: next.reason });
    if (next.reason === "plan") planFeature(next.itemId, named(next.itemId));
    else if (next.reason === "start") openBatchDecision([next.itemId]);
    else openGo({ scope: goScopeOf(itemOf(items, next.itemId), next.itemId), name: named(next.itemId) });
  };
  const openReminder = (row: ReminderRow) => {
    if (row.key === "gaps") void openRoadmapProposal(null);
    else if (row.runId) routeFactoryFromTab({ kind: "run", runId: row.runId, view: "run" });
    else if (row.key === "changes") routeFactoryFromTab({ kind: "change_request", itemId: row.itemId });
    else if (row.itemId) openItem(row.itemId);
    else if (row.hldFeatureId) void openHldFeature(row.hldFeatureId);
  };
  /** FFL-FR-AQAJ: the run of the action, else its item. */
  const openAction = (action: MaintainerAction) => {
    const { runId, itemId } = action;
    if (runId) return () => routeFactoryFromTab({ kind: "run", runId, view: "run" });
    return itemId ? () => openItem(itemId) : undefined;
  };
  const updatePlan = (merges: NonNullable<Brief["outside"]>) => {
    logInfo(["frontend"], "plan update requested", { merges: merges.length });
    void postAndOpen(roadmapTarget(null), outsideRequest(merges), () => openRoadmapProposal(null));
  };

  const parts = brief ? headline(brief) : [];
  const line = error && !brief ? "The brief is not available." : !brief ? "Loading…" : parts.length > 0 ? null : "Nothing changed.";
  const unset = brief?.setup ?? [];
  const answering = nicknameOf(unset[0]?.agentId ?? null);

  return (
    <section className="fac-brief" aria-label="Brief" data-testid="factory-brief">
      <button
        type="button"
        className="fac-brief__head"
        aria-expanded={!folded}
        aria-controls="factory-brief-body"
        onClick={() => onFolded(!folded)}
      >
        <span className="fac-brief__chevron" data-open={folded ? undefined : ""} aria-hidden="true" />
        <span className="fac-brief__headline" data-testid="factory-brief-headline">
          {line ??
            parts.map((part) => (
              <span key={part} className="fac-brief__count" data-tone={/stuck|for you/.test(part) ? "warn" : undefined}>
                {part}
              </span>
            ))}
        </span>
      </button>
      {!folded && (
        <div className="fac-brief__body" id="factory-brief-body">
          {error && (
            <p className="fac-brief__error" role="alert">
              {error}
            </p>
          )}
          {brief && (
            <>
              <FocusPart focus={brief.focus} choices={choices} label={named} onOpenItem={openItem} onSaved={setBrief} />
              {brief.waits.first.length > 0 && (
                <BriefPart
                  title="Waits for you"
                  rows={brief.waits.first.map((i): BriefRow => {
                    const route = inboxRoute(i, null);
                    return { key: i.id, name: i.title, fact: KIND_LOOK[i.kind].badge, onOpen: route ? () => routeFactoryFromTab(route) : undefined };
                  })}
                />
              )}
              {brief.stuck.length > 0 && (
                <BriefPart
                  title="Stuck"
                  rows={brief.stuck.map(({ itemId, root }): BriefRow => ({
                    key: itemId,
                    name: named(itemId),
                    fact: rootText(root, named),
                    tone: "warn",
                    stacked: true,
                    onOpen: () => (root.kind === "external" ? onOpenExternal(root.url) : openItem(root.itemId)),
                  }))}
                />
              )}
              {brief.next.length > 0 && (
                <BriefPart
                  title="Next"
                  rows={brief.next.map((n): BriefRow => ({
                    key: n.itemId,
                    name: named(n.itemId),
                    fact: n.inFocus ? "in the focus" : undefined,
                    onOpen: () => openItem(n.itemId),
                    action: (
                      <button type="button" className="btn btn--default btn--sm" aria-label={`${NEXT_ACTION[n.reason]} ${named(n.itemId)}`} onClick={() => act(n)}>
                        {NEXT_ACTION[n.reason]}
                      </button>
                    ),
                  }))}
                />
              )}
              {brief.running.length > 0 && (
                <BriefPart
                  title="Running"
                  rows={brief.running.map(({ itemId, latestRun }): BriefRow => ({
                    key: itemId,
                    name: named(itemId),
                    fact: latestRun ? (latestRun.phase === "work" ? `pass ${latestRun.pass}` : latestRun.phase) : undefined,
                    onOpen: () => openItem(itemId),
                  }))}
                />
              )}
              {brief.maintainer === null ? (
                <Unavailable title="Maintainer" />
              ) : (
                brief.maintainer &&
                brief.maintainer.length > 0 && <MaintainerPart actions={brief.maintainer} label={named} onOpen={openAction} />
              )}
              {brief.changed === null ? (
                <Unavailable title="Changed" />
              ) : (
                brief.changed.length > 0 && (
                  <BriefPart
                    title="Changed"
                    rows={brief.changed.map((c): BriefRow => ({
                      key: c.itemId,
                      name: named(c.itemId),
                      fact: changeText(c.before, c.after),
                      tone: c.after === "merged" ? "ok" : c.after === "failed" ? "warn" : undefined,
                      onOpen: () => openItem(c.itemId),
                    }))}
                  />
                )
              )}
              {brief.outside && brief.outside.length > 0 && (
                <BriefPart
                  title="Merged outside the Factory"
                  trailing={
                    <button type="button" className="btn btn--ghost btn--sm" onClick={() => updatePlan(brief.outside!)}>
                      Update the plan…
                    </button>
                  }
                  rows={brief.outside.map((m): BriefRow => ({ key: m.commit, name: m.title, fact: m.featureIds.join(", ") || undefined }))}
                >
                  {outsideFeatures(brief.outside).length > 0 && (
                    <p className="fac-brief__note">Concerns {outsideFeatures(brief.outside).join(", ")}</p>
                  )}
                </BriefPart>
              )}
              {brief.reminders === null ? (
                <Unavailable title="Reminders" />
              ) : (
                reminderRows(brief).length > 0 && (
                  <BriefPart
                    title="Reminders"
                    rows={reminderRows(brief).map((r): BriefRow => ({ key: r.key, name: r.text, onOpen: () => openReminder(r) }))}
                  />
                )
              )}
              {unset.length > 0 && !setupDismissed && (
                <div className="fac-brief__setup" data-testid="factory-brief-setup">
                  <p className="fac-brief__note">
                    {answering ? `@${answering} answers here, because no agent is chosen.` : "No agent is chosen, and none is ready to answer."}
                  </p>
                  <button type="button" className="btn btn--ghost btn--sm" onClick={() => void api.openSettingsWindow("project/factory")}>
                    Choose agent…
                  </button>
                  <button type="button" className="btn btn--ghost btn--sm" onClick={onDismissSetup}>
                    Dismiss
                  </button>
                </div>
              )}
              <div className="fac-brief__foot">
                <label className="fac-brief__since">
                  Since{" "}
                  <select className="select select--sm" value={pick} onChange={(e) => setPick(e.target.value as SincePick)}>
                    <option value="visit">last visit</option>
                    <option value="today">today</option>
                    <option value="week">last 7 days</option>
                  </select>
                </label>
                <button type="button" className="btn btn--ghost btn--sm" onClick={() => void endVisit()}>
                  Mark as read
                </button>
              </div>
            </>
          )}
        </div>
      )}
    </section>
  );
}

/** FFL-FR-ACQY: a part that the core could not read. */
function Unavailable({ title }: { title: string }) {
  return (
    <BriefPart title={title} rows={[]}>
      <p className="fac-brief__note">Not available now.</p>
    </BriefPart>
  );
}
