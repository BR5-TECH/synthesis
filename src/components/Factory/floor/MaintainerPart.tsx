/**
 * FFL-FR-AQAJ: what the Maintainer did since the visit started: one line with
 * the counts, which opens the list in place.
 */
import { useState } from "react";

import type { MaintainerAction } from "../../../types/maintainer";
import { formatRelative } from "../../ProjectPicker";
import { BriefPart, type BriefRow } from "./BriefPart";
import { actionText, actionsLine } from "./maintainerModel";

export function MaintainerPart({ actions, label, onOpen }: {
  actions: readonly MaintainerAction[];
  label: (itemId: string) => string;
  /** Null for an action that names no run and no item. */
  onOpen: (action: MaintainerAction) => (() => void) | undefined;
}) {
  const [open, setOpen] = useState(false);
  const rows = actions.map((a): BriefRow => ({
    key: a.id,
    name: `${actionText(a, label)}, ${formatRelative(a.at)}`,
    fact: a.reason,
    stacked: true,
    onOpen: onOpen(a),
  }));
  return (
    <BriefPart title="Maintainer" rows={open ? rows : []}>
      <button type="button" className="fac-brief__more" aria-expanded={open} data-testid="brief-maintainer" onClick={() => setOpen(!open)}>
        {actionsLine(actions)}
      </button>
    </BriefPart>
  );
}
