/**
 * DSD-FR-BRPV: whether the thing in the side still exists. It answers the words
 * of the line in the conversation, or null while the thing is there, or while
 * nothing is known about it.
 */
import { useEffect, useState } from "react";

import * as api from "../../../api";
import { onProjectTreeChanged } from "../../../events";
import type { SideThing } from "../../../state/dashboardView";
import type { FactoryPlan } from "../../../state/factoryPlan";
import type { FactoryState } from "../../../types";

/** A thing of the plan that neither the plan nor the Factory state has. */
export function goneFromPlan(
  side: SideThing | null,
  plan: FactoryPlan | null,
  state: FactoryState | null,
  isMilestone: (id: string) => boolean,
): boolean {
  if (!side || !("itemId" in side) || !plan || !state) return false;
  if (side.kind === "milestone") return !isMilestone(side.itemId);
  return !plan.byId.has(side.itemId) && !state.items.some((i) => i.itemId === side.itemId);
}

/** Whether the shown file was there and is gone. The tree event alone starts a read. */
export function useFileGone(path: string | null): boolean {
  const [gone, setGone] = useState<string | null>(null);
  useEffect(() => {
    // A file that comes back can be opened again.
    setGone(null);
    if (path === null) return;
    let live = true;
    const pending = onProjectTreeChanged(() => {
      api.loadArtifactContentsById(path).then(
        () => live && setGone(null),
        () => live && setGone(path),
      );
    });
    return () => {
      live = false;
      void pending.then((un) => un()).catch(() => {});
    };
  }, [path]);
  return path !== null && gone === path;
}
