/**
 * The changes of an agent to the tasks that the Go window shows
 * (`BTD-batch-decision.md` BTD-FR-LZQE to BTD-FR-CJYU). A change shows in the row
 * of its task, and the Go takes it.
 */
import { useEffect, useMemo, useState, useSyncExternalStore, type ReactNode } from "react";

import * as api from "../../api";
import { logInfo } from "../../logging";
import { factoryErrorMessage } from "../../state/factoryErrors";
import { rowId } from "../../state/mapPlan/derive";
import { MapPlanReviewStore } from "../../state/mapPlan/reviewStore";
import type { MapPlanProposal, MapPlanRow } from "../../types";
import { MapPlanContext, useMapPlan } from "../MapPlanProposal/host";
import { bodiesOf, TextDiff } from "../MapPlanProposal/BodyDiff";
import { useFactoryLoad } from "./useFactoryLoad";

type ChangeRow = Extract<MapPlanRow, { kind: "modify_draft" }>;

/** One waiting change of the name or the text of a task that a row of the window shows. */
export interface GoChange {
  /** The row of the window. */
  id: string;
  proposal: MapPlanProposal;
  row: ChangeRow;
}

/** A review store of the window, so that a proposal of its discussion has a place. */
export function GoReviewScope({ children }: { children: ReactNode }) {
  const [store] = useState(() => new MapPlanReviewStore());
  useEffect(() => () => store.dispose(), [store]);
  const value = useMemo(() => ({ store, host: null }), [store]);
  return <MapPlanContext.Provider value={value}>{children}</MapPlanContext.Provider>;
}

/**
 * BTD-FR-LZQE: the changes of a proposal, by the rows of the window, or null
 * where it holds something else. `rowOf` gives the row that shows a task.
 */
export function changesIn(proposal: MapPlanProposal, rowOf: (taskId: string) => string | undefined): GoChange[] | null {
  const out: GoChange[] = [];
  for (const row of proposal.rows) {
    if (row.state !== "waiting") continue;
    if (row.kind !== "modify_draft" || row.fields.changes.some((c) => c.field !== "name" && c.field !== "body")) return null;
    const id = rowOf(row.fields.draftId);
    if (id === undefined) return null;
    out.push({ id, proposal, row });
  }
  return out;
}

export interface GoChanges {
  changes: GoChange[];
  /** The proposals whose waiting rows all show in the window, by id. */
  shown: ReadonlyMap<string, GoChange[]>;
  /** Accept `taken`. It answers why it stopped, or null. */
  take: (taken: readonly GoChange[]) => Promise<string | null>;
  undo: (change: GoChange) => Promise<string | null>;
}

const same = (a: MapPlanRow | undefined, b: MapPlanRow): boolean => a?.state === "waiting" && JSON.stringify(a.fields) === JSON.stringify(b.fields);

export function useGoChanges(rowOf: (taskId: string) => string | undefined): GoChanges {
  const { store } = useMapPlan();
  useSyncExternalStore(store.subscribe, store.getVersion);
  // A change that waits since an earlier visit shows also while the discussion is closed.
  const inbox = useFactoryLoad("go_inbox", api.listFactoryInbox, { enabled: true, events: ["proposals"] });
  const waiting = inbox.data?.flatMap((i) => (i.proposalRef?.kind === "plan" && i.proposalRef.discussionId ? [i.proposalRef.discussionId] : [])) ?? [];
  const key = [...new Set(waiting)].sort().join(" ");
  useEffect(() => {
    for (const id of key.split(" ")) if (id) store.want(id);
  }, [key, store]);

  const shown = new Map<string, GoChange[]>();
  for (const list of store.snapshot().proposals.values()) {
    for (const proposal of list ?? []) {
      const own = changesIn(proposal, rowOf);
      if (own && own.length > 0) shown.set(proposal.id, own);
    }
  }
  const decide = async ({ proposal, row }: GoChange, action: "accept" | "reject"): Promise<string | null> => {
    const held = store.proposalOf(proposal.discussionId, proposal.id)?.rows.find((r) => r.key === row.key);
    if (!same(held, row)) return "The change is not the one that you read. Look at it again.";
    try {
      const ok = await store.decide(proposal.discussionId, proposal.id, row.key, action, true);
      const now = store.proposalOf(proposal.discussionId, proposal.id)?.rows.find((r) => r.key === row.key);
      logInfo(["frontend"], "change in the go window decided", { action, ok });
      if (ok && now?.state === (action === "accept" ? "accepted" : "rejected")) return null;
      return now?.error?.message ?? store.snapshot().refusals.get(rowId(proposal.id, row.key)) ?? "The change could not be saved.";
    } catch (e) {
      return factoryErrorMessage(e);
    }
  };
  return {
    changes: [...shown.values()].flat(),
    shown,
    take: async (taken) => {
      for (const [at, change] of taken.entries()) {
        const why = await decide(change, "accept");
        const done = at > 0 ? ` ${at === 1 ? "One other change is" : `${at} other changes are`} accepted.` : "";
        if (why) return `${change.row.fields.name}: ${why}${done}`;
      }
      return null;
    },
    undo: (change) => decide(change, "reject"),
  };
}

/** The name that a change gives to its task, or null. */
export function newNameOf({ row }: GoChange): string | null {
  const after = row.fields.changes.find((c) => c.field === "name")?.after;
  return typeof after === "string" ? after : null;
}

/** BTD-FR-LZQE: the new text of a task with marks, and the way back. */
export function ChangedText({ change, busy, onUndo }: { change: GoChange; busy: boolean; onUndo: () => void }) {
  const bodies = bodiesOf(change.row);
  const name = newNameOf(change);
  return (
    <>
      <div className="fac-go__change-head">
        <p className="fac-go__renamed">
          {name !== null && (
            <>
              <del>{change.row.fields.name}</del> <ins>{name}</ins>
            </>
          )}
        </p>
        <button type="button" className="btn btn--sm" disabled={busy} onClick={onUndo}>
          Undo the change
        </button>
      </div>
      {bodies && <TextDiff before={bodies.before ?? ""} after={bodies.after ?? ""} />}
    </>
  );
}

/** BTD-FR-CJYU: the line of a proposal in the discussion of the window. */
export function ChangeLine({ changes, onShow }: { changes: readonly GoChange[]; onShow: (id: string) => void }) {
  const names = changes.map((c) => newNameOf(c) ?? c.row.fields.name);
  return (
    <button type="button" className="fac-go__change-line" onClick={() => onShow(changes[0].id)}>
      Changed {names.length === 1 ? <b>{names[0]}</b> : `${names.length} tasks`}. <span>{names.length === 1 ? "It shows" : "They show"} in the window.</span>
    </button>
  );
}
