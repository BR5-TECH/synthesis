/**
 * The trace band of the selected HLD feature (`HLE-hld-editor.md`
 * HLE-FR-ZQZR, HLE-FR-JAHM, HLE-FR-FJSB): the breadcrumb, the feature, and the
 * counts of its plan items, change requests, runs, merged items, and off-HLD
 * items. A count expands its rows in a list that floats over the text, so the
 * text below never moves.
 */
import { useEffect, useState } from "react";

import { routeFactoryFromTab } from "../../../state/factoryTabs";
import { fileName } from "./hldModel";
import { countWords, TRACE_COUNTS, traceRows, type TraceCount } from "./traceModel";
import type { HldEditor } from "./useHldEditor";

export function HldTraceBand({ hld }: { hld: HldEditor }) {
  const [open, setOpen] = useState<TraceCount | null>(null);
  const selected = hld.selected;
  useEffect(() => setOpen(null), [selected]);
  if (selected === null) return null;
  const feature = hld.file.features.find((f) => f.id === selected);
  if (!feature) return null;
  const trace = hld.trace.data && hld.trace.data.feature.id === selected ? hld.trace.data : null;
  const rows = trace ? traceRows(trace, hld.state.data, hld.plan.data, hld.gaps.data) : null;
  return (
    <div className="hld-band" role="region" aria-label={`Trace of ${feature.id}`} data-testid="hld-trace-band">
      <div className="hld-band__crumb">
        {fileName(hld.path)}
        {feature.capability && <> › {feature.capability}</>}
      </div>
      <div className="hld-band__title">
        <span className="hld-band__id">{feature.id}</span> {feature.title}
      </div>
      <div className="hld-band__counts">
        {hld.trace.error && !rows && <span className="hld-band__error">{hld.trace.error}</span>}
        {rows &&
          TRACE_COUNTS.map((kind) => (
            <button
              key={kind}
              type="button"
              className="badge hld-band__count"
              aria-expanded={open === kind}
              disabled={rows[kind].length === 0}
              onClick={() => setOpen((o) => (o === kind ? null : kind))}
            >
              {countWords(kind, rows[kind].length)}
            </button>
          ))}
        <button type="button" className="btn btn--sm hld-band__plan" onClick={() => hld.planFeature(hld.file, feature.id)}>
          Plan this with @{hld.planner ?? "planner"}
        </button>
      </div>
      {rows && open && (
        <ul className="hld-band__list" aria-label={countWords(open, rows[open].length)}>
          {rows[open].map((row) => (
            <li key={row.key}>
              <button
                type="button"
                className="hld-band__row"
                onClick={() => {
                  setOpen(null);
                  routeFactoryFromTab(row.route);
                }}
              >
                <span className="hld-band__milestone">{row.milestone}</span>
                <span className="hld-band__label">{row.label}</span>
                <span className="hld-band__status">{row.status}</span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
