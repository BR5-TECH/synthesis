/** One part of the brief: a heading, and at most five rows with `N more` (FFL-FR-RLGR). */
import { useRef, useState, type ReactNode } from "react";

import { PART_CUT } from "./briefModel";

export interface BriefRow {
  key: string;
  /** The label and the name of the item, or the text of the row. */
  name: string;
  /** What is true about it, in words. */
  fact?: string;
  tone?: "warn" | "ok";
  /** The fact stands under the name: it can be as long as the title of an issue. */
  stacked?: boolean;
  onOpen?: () => void;
  action?: ReactNode;
}

export function BriefPart({ title, rows, trailing, children }: {
  title: string;
  rows: BriefRow[];
  trailing?: ReactNode;
  children?: ReactNode;
}) {
  const [all, setAll] = useState(false);
  const list = useRef<HTMLUListElement>(null);
  // The button goes, so the first new row takes the focus.
  const showAll = () => {
    setAll(true);
    requestAnimationFrame(() => list.current?.children[PART_CUT]?.querySelector("button")?.focus());
  };
  const shown = all ? rows : rows.slice(0, PART_CUT);
  return (
    <section className="fac-brief__part" aria-label={title}>
      <div className="fac-brief__part-head">
        <h4 className="fac-brief__part-title">{title}</h4>
        {trailing}
      </div>
      {children}
      {rows.length > 0 && (
        <ul className="fac-brief__rows" ref={list}>
          {shown.map((row) => (
            <li key={row.key} className="fac-brief__row">
              {row.onOpen ? (
                <button type="button" className="fac-brief__open" data-stacked={row.stacked ? "" : undefined} onClick={row.onOpen}>
                  <RowText row={row} />
                </button>
              ) : (
                <span className="fac-brief__open fac-brief__open--text">
                  <RowText row={row} />
                </span>
              )}
              {row.action}
            </li>
          ))}
        </ul>
      )}
      {shown.length < rows.length && (
        <button type="button" className="fac-brief__more" onClick={showAll}>
          {rows.length - shown.length} more
        </button>
      )}
    </section>
  );
}

function RowText({ row }: { row: BriefRow }) {
  return (
    <>
      <span className="fac-brief__name">{row.name}</span>
      {row.fact && (
        <span className="fac-brief__fact" data-tone={row.tone}>
          {row.fact}
        </span>
      )}
    </>
  );
}
