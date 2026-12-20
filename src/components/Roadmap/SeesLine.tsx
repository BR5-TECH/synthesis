/**
 * The Sees line of a Factory discussion (`FDS-factory-discussions.md`
 * FDS-FR-NGPJ, `RMP-roadmap-proposal.md` RMP-FR-OHTM): what the agent of the
 * thread receives for the selection of the surface.
 *
 * The list comes from `get_factory_discussion_context`. Where the call
 * refuses, the line shows what the surface knows itself, so it never claims
 * less isolation than the agent has: its last entry is always `no source code`.
 */
import { useEffect, useState } from "react";

import * as api from "../../api";
import { logWarn } from "../../logging";
import { factoryErrorCode } from "../../state/factoryErrors";
import type { FactoryDiscussionTarget, FactorySeesEntry, FactorySelection } from "../../types";

export function useFactorySees(
  target: FactoryDiscussionTarget,
  selection: FactorySelection,
  fallback: FactorySeesEntry[],
): FactorySeesEntry[] {
  const [entries, setEntries] = useState<FactorySeesEntry[] | null>(null);
  const key = JSON.stringify([target, selection]);
  useEffect(() => {
    let live = true;
    Promise.resolve()
      .then(() => api.getFactoryDiscussionContext(target, selection))
      .then(
        (sees) => {
          if (live) setEntries(sees.entries);
        },
        (e: unknown) => {
          if (!live) return;
          logWarn(["frontend"], "factory discussion context read failed", {
            surface: target.surface,
            code: factoryErrorCode(e),
          });
          setEntries(null);
        },
      );
    return () => {
      live = false;
    };
    // The key names the target and the selection.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);
  return entries ?? fallback;
}

export function SeesLine({ entries, testId }: { entries: readonly FactorySeesEntry[]; testId?: string }) {
  const shown = entries.filter((e) => e.kind !== "isolation");
  const isolation = entries.find((e) => e.kind === "isolation");
  return (
    <div className="fac-sees" data-testid={testId}>
      <span className="fac-sees__lead">Sees</span>
      {shown.map((e, i) => (
        <span key={`${e.kind}:${i}`} className="fac-sees__chip" data-kind={e.kind}>
          {e.label}
        </span>
      ))}
      <span className="fac-sees__isolation">· {isolation?.label ?? "no source code"}</span>
    </div>
  );
}
