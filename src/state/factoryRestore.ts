/**
 * TAB-FR-LQME: the check of the restored Factory tabs. A tab whose subject no
 * longer exists is dropped, as TAB-FR-MDKC drops a tab whose target is gone.
 *
 * The plan items and the runs come from one read of the Factory state. A
 * discussion, a request, and a drift check are read by their id, and only the
 * answer that they do not exist says that they are gone: a read that fails in
 * another way keeps the tab.
 */
import * as api from "../api";
import type { FactoryTabTarget, Tab } from "../types";

const DISCUSSION_NOT_FOUND = "discussion_not_found";
const UNKNOWN_REQUEST = "unknown_request";
const UNKNOWN_CHECK = "unknown_check";

function notFound(e: unknown, code: string): boolean {
  if (e === code) return true;
  return typeof e === "object" && e !== null && (e as { code?: unknown }).code === code;
}

/** The ids of the Factory tabs whose subject is gone. */
export async function factoryGone(tabs: Tab[]): Promise<Set<string>> {
  const targets = tabs.map((t) => [t.id, t.factory] as const).filter(
    (pair): pair is readonly [string, FactoryTabTarget] => pair[1] !== undefined,
  );
  const gone = new Set<string>();
  const needsState = targets.some(([, t]) => !["roadmap", "feature", "reconcile", "request", "conflicts", "drift"].includes(t.kind));
  if (needsState) {
    const state = await api.getFactoryState();
    const items = new Set(state.items.map((i) => i.itemId));
    const runs = new Set(state.items.flatMap((i) => i.runs));
    for (const [id, target] of targets) {
      if (target.kind === "run" && !runs.has(target.runId)) gone.add(id);
      if (
        (target.kind === "change_request" || target.kind === "merge" || target.kind === "plan_feature") &&
        !items.has(target.itemId)
      ) {
        gone.add(id);
      }
    }
  }
  await Promise.all(
    targets.map(async ([id, target]) => {
      try {
        if (target.kind === "request") await api.getIntakeRequest(target.requestId);
        else if (target.kind === "drift") await api.readDriftCheck(target.checkId);
        else if (target.kind === "roadmap" || target.kind === "feature") await api.readDiscussion(target.discussionId);
      } catch (e) {
        const code = target.kind === "request" ? UNKNOWN_REQUEST : target.kind === "drift" ? UNKNOWN_CHECK : DISCUSSION_NOT_FOUND;
        if (notFound(e, code)) gone.add(id);
      }
    }),
  );
  return gone;
}
