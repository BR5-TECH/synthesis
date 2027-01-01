/**
 * The Gaps view of the HLD panel (`HPN-hld-panel.md` HPN-FR-QMTB, HPN-FR-DHZX,
 * HPN-FR-HCWD, HPN-FR-ZNFJ, HPN-FR-YERB): the gap analysis of the project in
 * groups, and the choices of the author on a row.
 */
import { useState } from "react";

import { ShelfDialog, shelfEntryOf, takeOffShelf } from "../Factory/ItemDialogs";
import { openHldFile } from "../../state/factoryTabs";
import type { ActiveHldEditor } from "../Editor/hld/activeHldEditor";
import type { HldProject } from "../Editor/hld/useHldProject";
import { filteredGroups, gapCount, type GapGroup, type GapRow } from "./gapsModel";
import { PanelList, PanelMessage } from "./PanelBody";
import { decidePart, shelfTargetOf } from "./PartMenu";

/** The name of a row. A requirement ID stands in the monospace face before its title. */
function RowName({ row }: { row: GapRow }) {
  const { target, name } = row;
  if (!target || target.requirementId !== target.key) return <>{name}</>;
  return (
    <>
      <span className="hld-panel__id">{target.key}</span>
      {target.title !== target.key && ` ${target.title}`}
    </>
  );
}

/** HPN-FR-HCWD: go to a part, in the active Editor tab or in the tab of its document. */
function goToPart(active: ActiveHldEditor | null, path: string, part: string): void {
  if (active?.path === path) active.reveal(part);
  else openHldFile(path, { featureId: part });
}

/** HPN-FR-YERB: a decision that names no part, or an entry of the shelf that does. */
function removeDecision(project: HldProject, name: string): void {
  const target = shelfTargetOf(name);
  const shelved = shelfEntryOf(project.state.data?.shelf ?? [], target) !== null;
  if (shelved) void takeOffShelf(target);
  if (!shelved || project.gaps.data?.decisions.some((d) => d.part === name)) void decidePart(name, null);
}

function Row({
  project,
  active,
  row,
  document,
}: {
  project: HldProject;
  active: ActiveHldEditor | null;
  row: GapRow;
  /** HPN-FR-DHZX: the name of the document of the part, or null. */
  document: string | null;
}) {
  const [shelving, setShelving] = useState(false);
  const { target } = row;
  const body = (
    <>
      <span className="hld-gaps__name">
        <RowName row={row} />
      </span>
      {document && <span className="hld-gaps__detail">{document}</span>}
      {row.details.map((detail, i) => (
        <span key={i} className="hld-gaps__detail">
          {detail}
        </span>
      ))}
    </>
  );
  return (
    <li className="hld-gaps__row" data-selected={target && target.path === active?.path && target.key === active.selected ? "true" : undefined}>
      {target ? (
        <button type="button" className="hld-gaps__main" onClick={() => goToPart(active, target.path, target.key)}>
          {body}
        </button>
      ) : (
        <div className="hld-gaps__main">{body}</div>
      )}
      {row.offers === "no_ticket" && (
        <div className="hld-gaps__offers">
          <button type="button" className="btn btn--ghost btn--sm" onClick={() => void decidePart(row.name, "no_ticket")}>
            No ticket needed
          </button>
          <button type="button" className="btn btn--ghost btn--sm" onClick={() => setShelving(true)}>
            Put on the shelf…
          </button>
        </div>
      )}
      {(row.offers === "remove_decision" || row.offers === "take_off_shelf") && (
        <div className="hld-gaps__offers">
          <button type="button" className="btn btn--ghost btn--sm" onClick={() => removeDecision(project, row.name)}>
            {row.offers === "remove_decision" ? "Remove decision" : "Take off the shelf"}
          </button>
        </div>
      )}
      {shelving && <ShelfDialog target={shelfTargetOf(row.name)} name={row.name} onClose={() => setShelving(false)} />}
    </li>
  );
}

export function GapsView({
  project,
  active,
  groups,
  needle,
  documentName,
}: {
  project: HldProject;
  active: ActiveHldEditor | null;
  groups: readonly GapGroup[];
  needle: string;
  /** HPN-FR-DHZX: the name of the document at a path, or null where the rows do not show it. */
  documentName: (path: string) => string | null;
}) {
  const gaps = project.gaps.data;
  if (!gaps) return <PanelMessage>{project.gaps.error ?? "Reading the gaps…"}</PanelMessage>;
  const documentOf = (row: GapRow) => (row.target ? documentName(row.target.path) : null);
  const shown = filteredGroups(groups, needle, documentOf);
  if (groups.length > 0 && shown.length === 0) return <PanelMessage>No gap matches this filter.</PanelMessage>;
  const none = gaps.checkedAt === null
    ? `No check ran yet. Ask ${project.planner ?? "an agent"} what is missing in the HLD.`
    : "No gaps";
  if (shown.length === 0) return <PanelMessage>{none}</PanelMessage>;
  return (
    <PanelList>
      {gapCount(groups) === 0 && <p className="hld-panel__note">{none}</p>}
      {shown.map((group) => (
        <section key={group.title} className="hld-gaps__group" aria-label={group.title}>
          <h4 className="hld-gaps__head">{group.title}</h4>
          <ul className="hld-panel__list">
            {group.rows.map((row) => (
              <Row key={row.key} project={project} active={active} row={row} document={documentOf(row)} />
            ))}
          </ul>
        </section>
      ))}
    </PanelList>
  );
}
