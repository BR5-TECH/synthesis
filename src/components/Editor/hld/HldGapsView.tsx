/**
 * The Gaps view of the HLD outline (`HLE-hld-editor.md` HLE-FR-QMTB,
 * HLE-FR-HCWD, HLE-FR-ZNFJ): the gap analysis of the project in groups, and the
 * choices of the author on a row.
 */
import { useState } from "react";

import { ShelfDialog, shelfEntryOf, takeOffShelf } from "../../Factory/ItemDialogs";
import { gapCount, NO_CHECK_NOTE, type GapGroup, type GapRow } from "./gapsModel";
import { decidePart, shelfTargetOf } from "./PartMenu";
import type { HldEditor } from "./useHldEditor";

/** The name of a row. A requirement ID stands in the monospace face before its title. */
function RowName({ row }: { row: GapRow }) {
  const { target, name } = row;
  if (!target || target.requirementId !== target.key) return <>{name}</>;
  return (
    <>
      <span className="hld-outline__id">{target.key}</span>
      {target.title !== target.key && ` ${target.title}`}
    </>
  );
}

/** HLE-FR-ZNFJ: a decision that names no part, or an entry of the shelf that does. */
function removeDecision(hld: HldEditor, name: string): void {
  const target = shelfTargetOf(name);
  const shelved = shelfEntryOf(hld.state.data?.shelf ?? [], target) !== null;
  if (shelved) void takeOffShelf(target);
  if (!shelved || hld.gaps.data?.decisions.some((d) => d.part === name)) void decidePart(name, null);
}

function Row({ hld, row }: { hld: HldEditor; row: GapRow }) {
  const [shelving, setShelving] = useState(false);
  const { target } = row;
  const body = (
    <>
      <span className="hld-gaps__name">
        <RowName row={row} />
      </span>
      {row.details.map((detail, i) => (
        <span key={i} className="hld-gaps__detail">
          {detail}
        </span>
      ))}
    </>
  );
  return (
    <li className="hld-gaps__row" data-selected={target && target.path === hld.path && target.key === hld.selected ? "true" : undefined}>
      {target ? (
        <button type="button" className="hld-gaps__main" onClick={() => hld.activate(target.path, target.key)}>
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
          <button type="button" className="btn btn--ghost btn--sm" onClick={() => removeDecision(hld, row.name)}>
            {row.offers === "remove_decision" ? "Remove decision" : "Take off the shelf"}
          </button>
        </div>
      )}
      {shelving && <ShelfDialog target={shelfTargetOf(row.name)} name={row.name} onClose={() => setShelving(false)} />}
    </li>
  );
}

export function HldGapsView({ hld, groups }: { hld: HldEditor; groups: readonly GapGroup[] }) {
  if (!hld.gaps.data) {
    return <p className="hld-outline__empty">{hld.gaps.error ?? "Reading the gaps…"}</p>;
  }
  return (
    <>
      {gapCount(groups) === 0 && (
        <p className="hld-outline__empty">{hld.gaps.data.checkedAt === null ? NO_CHECK_NOTE : "No gaps"}</p>
      )}
      {groups.map((group) => (
        <section key={group.title} className="hld-gaps__group" aria-label={group.title}>
          <h4 className="hld-gaps__head">{group.title}</h4>
          <ul className="hld-outline__list">
            {group.rows.map((row) => (
              <Row key={row.key} hld={hld} row={row} />
            ))}
          </ul>
        </section>
      ))}
    </>
  );
}
