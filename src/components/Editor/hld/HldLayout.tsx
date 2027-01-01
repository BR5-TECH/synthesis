/**
 * Where the HLD parts stand in the Editor tab of an HLD file
 * (`HLE-hld-editor.md`): the outline at the leading side of the document
 * column (HLE-FR-WXMB), the trace band above the editing surface
 * (HLE-FR-ZQZR), and the subject of the next message in the discussion column
 * (HLE-FR-BABV).
 */
import { useEffect, useRef, useState } from "react";
import type { CSSProperties, MouseEvent, ReactNode } from "react";

import { withQuote } from "../../../state/messageSubject";
import { SubjectChip } from "../../discussion/SubjectChip";
import { PointMenu } from "../../PointMenu";
import { partLabel } from "./hldModel";
import { HldOutline } from "./HldOutline";
import { OutlineSplitter, useOutlineWidth } from "./HldOutlineSplitter";
import { HldTraceBand } from "./HldTraceBand";
import type { HldEditor } from "./useHldEditor";

/**
 * HLE-FR-TVLF: the context menu of a selection in the document. With no
 * selection, the menu of the system shows.
 */
function useSelectionMenu(hld: HldEditor) {
  const [at, setAt] = useState<{ x: number; y: number; text: string; plan: () => void; opener: HTMLElement | null } | null>(null);
  const open = (e: MouseEvent) => {
    const opener = (e.target as Element).closest<HTMLElement>("textarea, .ProseMirror");
    if (!opener) return;
    const selected = hld.selectionPlan();
    if (!selected) return;
    e.preventDefault();
    setAt({ x: e.clientX, y: e.clientY, opener, ...selected });
  };
  const shown = at && (
    <PointMenu
      label="Actions of the selected text"
      at={at}
      opener={at.opener}
      onClose={() => setAt(null)}
      entries={[
        { label: `Plan this with @${hld.planner ?? "planner"}`, onSelect: at.plan },
        // The menu stands in place of the one of the system, so it keeps its Copy.
        { label: "Copy", onSelect: () => void document.execCommand("copy") },
      ]}
    />
  );
  return { open, shown };
}

export function HldDocumentLayout({ hld, children }: { hld: HldEditor; children: ReactNode }) {
  const layoutRef = useRef<HTMLDivElement>(null);
  const outline = useOutlineWidth(layoutRef);
  const menu = useSelectionMenu(hld);
  // HLE-FR-KQDM: the outline takes its width from this variable (HLE-FR-CNSY).
  const style = { "--hld-outline-width": `${outline.width}px` } as CSSProperties;
  return (
    <div
      ref={layoutRef}
      className="hld-layout"
      style={style}
      data-outline={hld.outlineHidden ? "hidden" : "shown"}
      data-dragging={outline.dragging ? "true" : undefined}
    >
      {/* The row is inside the container, so a narrow layout can stack the outline above the document. */}
      <div className="hld-layout__row">
        {!hld.outlineHidden && <HldOutline hld={hld} />}
        {!hld.outlineHidden && !outline.stacked && <OutlineSplitter outline={outline} />}
        <div className="hld-layout__doc" onContextMenu={menu.open}>
          <HldTraceBand hld={hld} />
          {children}
          {menu.shown}
        </div>
      </div>
    </div>
  );
}

/** HLE-FR-BABV: the selected part is the subject of the next message. */
export function useHldSubject(hld: HldEditor | null | undefined): {
  chip: ReactNode;
  /** The text of a message with the part that it is about. */
  about: (body: string) => string;
} {
  const [dropped, setDropped] = useState<string | null>(null);
  const selected = hld?.selected ?? null;
  // The chip that the author removed comes back when another part is selected.
  useEffect(() => setDropped((held) => (held === selected ? held : null)), [selected]);
  const part = selected && dropped !== selected ? hld?.file.parts.find((p) => p.key === selected) : undefined;
  const label = part ? partLabel(part) : null;
  return {
    chip: label ? <SubjectChip label={label} onRemove={() => setDropped(selected)} /> : null,
    about: (body) => (label ? withQuote(body, { label, quote: { text: "", from: `About ${label}` } }) : body),
  };
}

/**
 * HLE-FR-AIDV: a new discussion addresses first the agent of the
 * `architecture` slot. A body that already names an agent stays as it is.
 */
export function addressed(body: string, nickname: string | null): string {
  if (!nickname || /(^|\s)@[\w.-]+/.test(body)) return body;
  return `@${nickname} ${body}`;
}
