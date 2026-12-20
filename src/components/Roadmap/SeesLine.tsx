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
import { opensEntry } from "../Factory/floor/floorModel";

export function useFactorySees(
  target: FactoryDiscussionTarget,
  selection: FactorySelection,
  fallback: FactorySeesEntry[],
  /** FFL-FR-FKUE: a value that moves on each `"factory changed"`, so the line is read again. */
  revision: number = 0,
): FactorySeesEntry[] {
  const [entries, setEntries] = useState<FactorySeesEntry[] | null>(null);
  const key = JSON.stringify([target, selection, revision]);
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

export function SeesLine({
  entries,
  testId,
  onOpen,
}: {
  entries: readonly FactorySeesEntry[];
  testId?: string;
  /** FFL-FR-FKUE: open the item, the run, or the HLD feature of a chip. Absent, no chip opens. */
  onOpen?: (entry: FactorySeesEntry) => void;
}) {
  const shown = entries.filter((e) => e.kind !== "isolation");
  const isolation = entries.find((e) => e.kind === "isolation");
  return (
    <div className="fac-sees" data-testid={testId}>
      <span className="fac-sees__lead">Sees</span>
      {shown.map((e, i) =>
        onOpen && opensEntry(e) ? (
          <button
            key={`${e.kind}:${i}`}
            type="button"
            className="fac-sees__chip fac-sees__chip--open"
            data-kind={e.kind}
            title={`Open ${e.label}`}
            onClick={() => onOpen(e)}
          >
            {e.label}
          </button>
        ) : (
          <span key={`${e.kind}:${i}`} className="fac-sees__chip" data-kind={e.kind}>
            {e.label}
          </span>
        ),
      )}
      <span className="fac-sees__isolation">· {isolation?.label ?? "no source code"}</span>
    </div>
  );
}
