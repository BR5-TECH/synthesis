/**
 * `MIV-map-issue-view.md`: the large view of one item of the board, in the
 * shape of an issue page of a ticket system. A header, a text column with the
 * title and the rich body, a properties column, and a discussion column. It
 * covers the canvas, is not modal, and holds every edit of the selected item
 * (MIV-FR-HHQR).
 */
import { isImeComposing } from "../../../imeComposition";
import { useEffect, useRef, useState } from "react";

import type { ArtifactOption } from "../../../hooks/useProjectArtifacts";
import type { FlowDocument, FlowItem, FlowItemKind } from "../../../state/flowDocument";
import { Icon } from "../../icons";
import { useWindowWidth } from "../../SpecMap/useElementSize";
import type { Reference } from "../geometry";
import type { ItemFacts } from "../items";
import { kindLabel } from "../kindGlyphs";
import type { ItemEditHandlers } from "../panelSections";
import type { IssueViewColumns, IssueViewDiscussion, IssueViewParts, UnsavedTexts } from "./host";
import { IssueHeader, PropertiesSummary } from "./IssueHeader";
import { IssueMain } from "./IssueMain";
import { IssueProperties } from "./IssueProperties";
import { WidthSplitter } from "./WidthSplitter";

/** MIV-FR-BYHD / MIV-FR-IIMQ: from this window width the columns stand side by side. */
export const SIDE_BY_SIDE_WIDTH = 1440;

export interface IssueViewProps {
  doc: FlowDocument;
  item: FlowItem;
  facts: ItemFacts;
  references: Reference[];
  artifacts: ArtifactOption[];
  treeLoaded: boolean;
  inert: boolean;
  handlers: ItemEditHandlers;
  creating: boolean;
  /** MIV-FR-XMMS: rename the item to `name`. */
  onRenameTo: (name: string) => void;
  kindFilter?: (kind: FlowItemKind) => boolean;
  /** The number of an item in the tracker, or undefined where it has none. */
  numberOf: (itemId: string) => number | undefined;
  /** MIV-FR-PMCA: the descriptions that are not saved. */
  texts: UnsavedTexts;
  /** MIV-FR-PMCA: a save of the description landed, and no text is left to save. */
  onTextSaved?: () => void;
  /** MIV-FR-LSAS: the Factory approved the item. */
  approved: boolean;
  /** MIV-FR-HOAE: advances each time the view opens and takes the focus; 0 takes none. */
  focusSignal: number;
  onOpenTracker: (url: string) => void;
  /** MIV-FR-CGYO: the name of the milestone that holds the item. */
  milestone: string | null;
  /** MIV-FR-HIHD: absent where no item comes before or after. */
  onPrevious?: () => void;
  onNext?: () => void;
  /** MIV-FR-THGX: the side columns that show. */
  columns: IssueViewColumns;
  /** MIV-FR-ZXWQ: the discussion of the item, where the host has one. */
  discussion?: IssueViewDiscussion;
  onShowOnMap: () => void;
  onShowItem: (itemId: string) => void;
  onClose: () => void;
  parts: IssueViewParts;
}

/** MIV-FR-HGGS: the accessible name: the address and the name of the item. */
export function issueViewName(item: FlowItem, facts: ItemFacts): string {
  const name = item.name || "Unnamed";
  const ref = facts.tracker?.facts.ref;
  if (ref?.kind === "issue") return `Issue #${ref.number} ${name}`;
  if (item.kind === "milestone") return `Milestone ${name}`;
  return `${kindLabel(item.kind)} ${name}`;
}

export function IssueView(props: IssueViewProps) {
  const { item, facts } = props;
  const sheet = useRef<HTMLDivElement>(null);

  const { columns, discussion } = props;

  // MIV-FR-HOAE: a view the author opened takes the focus, once for each item.
  const { focusSignal } = props;
  useEffect(() => {
    if (focusSignal > 0) sheet.current?.focus({ preventScroll: true });
  }, [focusSignal]);

  const wide = useWindowWidth() >= SIDE_BY_SIDE_WIDTH;
  const talk = discussion !== undefined && columns.discussion;
  // MIV-FR-IIMQ: in the shared column, the discussion collapses the properties.
  const [expanded, setExpanded] = useState(!talk);
  useEffect(() => setExpanded(!talk), [talk]);
  const body = useRef<HTMLDivElement>(null);

  // MIV-FR-HGGS: a pinch over the view zooms nothing. The canvas listens for
  // pinches on an ancestor, so the view keeps them to itself.
  useEffect(() => {
    const el = sheet.current;
    if (!el) return;
    const keep = (e: Event) => {
      const wheel = e as WheelEvent;
      if (e.type === "wheel" && !wheel.ctrlKey && !wheel.metaKey) return;
      e.stopPropagation();
      e.preventDefault();
    };
    const kinds = ["wheel", "gesturestart", "gesturechange", "gestureend"];
    for (const kind of kinds) el.addEventListener(kind, keep, { passive: false });
    return () => {
      for (const kind of kinds) el.removeEventListener(kind, keep);
    };
  }, []);

  return (
    <div
      ref={sheet}
      className="miv-sheet"
      role="dialog"
      aria-modal="false"
      aria-label={issueViewName(item, facts)}
      tabIndex={-1}
      data-testid="map-issue-view"
      data-item={item.id}
      onKeyDown={(e) => {
        // MIV-FR-YPWK: Escape closes the view. A field that handles Escape
        // itself stops it first (MIV-FR-SWZY).
        if (e.key === "Escape" && !isImeComposing(e)) {
          e.stopPropagation();
          props.onClose();
        }
      }}
    >
      <IssueHeader
        item={item}
        facts={facts}
        milestone={props.milestone}
        actions={props.parts.actions}
        inert={props.inert}
        onPrevious={props.onPrevious}
        onNext={props.onNext}
        propertiesShown={columns.properties}
        onToggleProperties={() => columns.onChange({ properties: !columns.properties })}
        discussion={
          discussion && {
            shown: talk,
            count: discussion.count,
            onToggle: () => columns.onChange({ discussion: !talk }),
          }
        }
        onOpenTracker={props.onOpenTracker}
        onShowOnMap={props.onShowOnMap}
        onRemove={props.handlers.onRemove}
        onClose={props.onClose}
      />
      <div ref={body} className="miv-body-grid" data-layout={wide ? "wide" : "stacked"}>
        {/* The parts of one item: another item mounts them again, so an edit in progress is committed (MIV-FR-BEZE). */}
        <IssueMain key={item.id} {...props} />
        {(columns.properties || talk) && (
          <div className="miv-sides">
            {columns.properties && (
              <aside className="miv-side" aria-label="Properties">
                {wide ? (
                  <header className="miv-side__head">
                    <span className="t-eyebrow">Properties</span>
                  </header>
                ) : (
                  <button
                    type="button"
                    className="miv-side__head miv-side__head--toggle"
                    aria-label="Properties"
                    aria-expanded={expanded}
                    data-testid="miv-properties-head"
                    onClick={() => setExpanded(!expanded)}
                  >
                    <span className="t-eyebrow">Properties</span>
                    {!expanded && (
                      <span className="miv-side__summary">
                        <PropertiesSummary facts={facts} milestone={props.milestone} />
                      </span>
                    )}
                    <Icon.Caret size={12} className="icon miv-side__caret" />
                  </button>
                )}
                {(wide || expanded) && <IssueProperties key={item.id} {...props} />}
              </aside>
            )}
            {talk && (
              <>
                {wide && (
                  <WidthSplitter
                    width={columns.discussionWidth}
                    onChange={(discussionWidth) => columns.onChange({ discussionWidth })}
                    boundsRef={body}
                  />
                )}
                <div
                  className="miv-talk"
                  style={wide ? { width: columns.discussionWidth } : undefined}
                  data-testid="miv-discussion"
                  // MIV-FR-YPWK: Escape in the column closes no view.
                  onKeyDown={(e) => {
                    if (e.key === "Escape") e.stopPropagation();
                  }}
                >
                  {discussion.column}
                </div>
              </>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
