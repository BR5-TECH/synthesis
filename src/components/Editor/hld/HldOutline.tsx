/**
 * The HLD outline pane of an HLD file (`HLE-hld-editor.md` HLE-FR-WXMB,
 * HLE-FR-ESMW, HLE-FR-MJHZ): the switch of its two views, the view, and the
 * Decompose, Analyze gaps, and Convert HLD IDs actions.
 */
import { useState, type ReactNode } from "react";

import { Icon } from "../../icons";
import { gapCount, gapGroups } from "./gapsModel";
import { HldConversionDialog } from "./HldConversionDialog";
import { HldGapsView } from "./HldGapsView";
import { HldHeadings } from "./HldHeadings";
import type { HldEditor, HldView } from "./useHldEditor";

const VIEWS: readonly HldView[] = ["outline", "gaps"];

/** HLE-FR-MJHZ: one action of the footer. A narrow outline cuts the label, so the tooltip holds it. */
function FootAction({ variant, icon, label, onClick }: { variant: string; icon: ReactNode; label: string; onClick: () => void }) {
  return (
    <button type="button" className={`btn btn--sm hld-outline__action ${variant}`} title={label} onClick={onClick}>
      {icon}
      <span className="hld-outline__action-label">{label}</span>
    </button>
  );
}

export function HldOutline({ hld }: { hld: HldEditor }) {
  const [converting, setConverting] = useState(false);
  const itemName = (id: string) => hld.plan.data?.byId.get(id)?.name ?? id;
  const groups = gapGroups(hld.gaps.data, hld.index, itemName, hld.state.data?.shelf);
  const planner = hld.planner ?? "planner";
  return (
    <aside className="hld-outline" aria-label="HLD outline" data-testid="hld-outline">
      <div className="hld-outline__head">
        <div
          className="hld-outline__views"
          role="tablist"
          aria-label="Outline view"
          onKeyDown={(e) => {
            if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return;
            e.preventDefault();
            hld.setView(hld.view === "outline" ? "gaps" : "outline");
            e.currentTarget.querySelector<HTMLElement>('[aria-selected="false"]')?.focus();
          }}
        >
          {VIEWS.map((view) => (
            <button
              key={view}
              type="button"
              role="tab"
              className="hld-outline__view"
              aria-selected={hld.view === view}
              tabIndex={hld.view === view ? 0 : -1}
              onClick={() => hld.setView(view)}
            >
              {view === "outline" ? "Outline" : "Gaps"}
              {view === "gaps" && hld.gaps.data && <span className="hld-outline__count">{gapCount(groups)}</span>}
            </button>
          ))}
        </div>
      </div>
      <div className="hld-outline__body" role="tabpanel" aria-label={hld.view === "outline" ? "Outline" : "Gaps"}>
        {hld.view === "outline" ? <HldHeadings hld={hld} /> : <HldGapsView hld={hld} groups={groups} />}
      </div>
      <div className="hld-outline__foot">
        <div className="hld-outline__actions">
          <FootAction variant="btn--primary" icon={<Icon.Boxes size={12} />} label={`Decompose with @${planner}…`} onClick={hld.decompose} />
          <FootAction variant="btn--default" icon={<Icon.Search size={12} />} label={`Analyze gaps with @${planner}…`} onClick={hld.analyzeGaps} />
          {hld.index.legacyIds && (
            <FootAction variant="btn--ghost" icon={<Icon.Refresh size={12} />} label="Convert HLD IDs…" onClick={() => setConverting(true)} />
          )}
        </div>
      </div>
      {/* Outside the condition: a done conversion removes the button, and the dialog shows its result. */}
      {converting && <HldConversionDialog onClose={() => setConverting(false)} />}
    </aside>
  );
}
