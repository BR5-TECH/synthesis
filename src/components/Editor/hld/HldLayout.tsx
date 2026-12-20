/**
 * Where the HLD parts stand in the Editor tab of an HLD file
 * (`HLE-hld-editor.md`): the outline at the leading side of the document
 * column (HLE-FR-WXMB), the trace band above the editing surface
 * (HLE-FR-ZQZR), and the Sees line in the header of the discussion column
 * (HLE-FR-BABV).
 */
import type { ReactNode } from "react";

import { fileName } from "./hldModel";
import { HldOutline } from "./HldOutline";
import { HldTraceBand } from "./HldTraceBand";
import type { HldEditor } from "./useHldEditor";

export function HldDocumentLayout({ hld, children }: { hld: HldEditor; children: ReactNode }) {
  return (
    <div className="hld-layout" data-outline={hld.outlineHidden ? "hidden" : "shown"}>
      {/* The row is inside the container, so a narrow layout can stack the outline above the document. */}
      <div className="hld-layout__row">
        {!hld.outlineHidden && <HldOutline hld={hld} />}
        <div className="hld-layout__doc">
          <HldTraceBand hld={hld} />
          {children}
        </div>
      </div>
    </div>
  );
}

/** HLE-FR-BABV: what the agent of the discussion sees. It follows the selected feature. */
export function HldSeesLine({ hld }: { hld: HldEditor }) {
  const feature = hld.selected ? hld.file.features.find((f) => f.id === hld.selected) : undefined;
  return (
    <div className="fac-sees" data-testid="hld-sees">
      <span className="fac-sees__lead">Sees</span>
      <span className="fac-sees__chip">{fileName(hld.path)}</span>
      {feature && (
        <span className="fac-sees__chip">
          {feature.id} · {feature.title}
        </span>
      )}
      <span className="fac-sees__chip">plan</span>
      <span className="fac-sees__isolation">· no source code</span>
    </div>
  );
}

/**
 * HLE-FR-AIDV: a new discussion addresses first the agent of the
 * `architecture` slot. A body that already names an agent stays as it is.
 */
export function addressed(body: string, nickname: string | null): string {
  if (!nickname || /(^|\s)@[\w.-]+/.test(body)) return body;
  return `@${nickname} ${body}`;
}
