/**
 * The row menu of a heading in the HLD panel (`HPN-hld-panel.md` HPN-FR-VWFZ,
 * `HLE-hld-editor.md` HLE-FR-TVLF): Plan this, and the choices of the author for the
 * part of the heading.
 */
import { useState } from "react";

import * as api from "../../api";
import { logInfo, logWarn } from "../../logging";
import { factoryErrorCode } from "../../state/factoryErrors";
import { showFactoryRefusal } from "../../state/factoryToasts";
import type { HldPartDecision, ShelfTarget } from "../../types";
import { ShelfDialog, takeOffShelf } from "../Factory/ItemDialogs";
import { OverflowMenu, type OverflowMenuEntry } from "../OverflowMenu";
import { findPart } from "../Editor/hld/hldModel";
import type { HldProject } from "../Editor/hld/useHldProject";

/** HPN-FR-ZNFJ: store the decision of the author. A refusal shows in an Error toast. */
export async function decidePart(part: string, decision: HldPartDecision | null): Promise<void> {
  try {
    await api.decideHldPart(part, decision);
    logInfo(["frontend"], "hld part decided", { decision: decision ?? "removed" });
  } catch (error) {
    logWarn(["frontend"], "hld part decision refused", { code: factoryErrorCode(error) });
    showFactoryRefusal("The decision was not saved", error);
  }
}

export const shelfTargetOf = (part: string): ShelfTarget => ({ kind: "hld_feature", featureId: part });

export function PartMenu({
  project,
  path,
  part,
  heading,
}: {
  project: HldProject;
  path: string;
  /** The name of the part of the heading, or null where the index has none. */
  part: string | null;
  /** The text of the heading. */
  heading: string;
}) {
  const [shelving, setShelving] = useState(false);
  const entries: OverflowMenuEntry[] = [
    {
      label: `Plan this with @${project.planner ?? "planner"}`,
      // A heading with no part has no name, so the request quotes its text.
      onSelect: () => project.planPart(path, part, part === null ? heading : undefined),
    },
  ];
  if (part !== null) {
    // A decision and a shelf entry can hold an earlier name of the part, as `<section> > <title>`.
    const named = (name: string) => findPart(project.index, name)?.part.key === part;
    const decision = project.gaps.data?.decisions.find((d) => named(d.part))?.decision;
    const entry = (project.state.data?.shelf ?? []).find(
      (e) => e.target.kind === "hld_feature" && named(e.target.featureId),
    );
    const target = entry?.target ?? shelfTargetOf(part);
    const shelved = entry !== undefined;
    if (decision !== "no_ticket") {
      entries.push({ label: "No ticket needed", onSelect: () => void decidePart(part, "no_ticket") });
    }
    if (decision) entries.push({ label: "Remove decision", onSelect: () => void decidePart(part, null) });
    entries.push(
      shelved
        ? { label: "Take off the shelf", onSelect: () => void takeOffShelf(target) }
        : { label: "Put on the shelf…", onSelect: () => setShelving(true) },
    );
  }
  return (
    <>
      <OverflowMenu floating label={`Actions of ${heading}`} toggleClassName="hld-panel__menu" entries={entries} />
      {shelving && part !== null && (
        <ShelfDialog target={shelfTargetOf(part)} name={part} onClose={() => setShelving(false)} />
      )}
    </>
  );
}
