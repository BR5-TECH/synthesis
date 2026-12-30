/**
 * The right side of the Dashboard (`DSD-dashboard-side.md`): one thing at a
 * time, with its name, the way back, its tab, and **Close**. The content of a
 * thing is that of its tab, with no discussion column (DSD-FR-YRMU).
 */
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type PointerEvent, type ReactNode, type RefObject } from "react";

import { logDebug } from "../../../logging";
import { MAX_SIDE_SHARE, MIN_SIDE_SHARE, type SideThing } from "../../../state/dashboardView";
import { Icon } from "../../icons";
import { AskSelection } from "./AskSelection";
import { SideMemory } from "./useKept";
import { EmbeddedSurface } from "../../TaskDiscussion/embeddedSurface";
import { FactoryTabSurface } from "../../Factory/tabs/FactoryTabView";
import type { FactoryTabTarget } from "../../../types";

/** The Factory tab that shows a thing, or null for a thing that has none. */
export function tabOf(thing: SideThing): FactoryTabTarget | null {
  switch (thing.kind) {
    case "feature":
      return { kind: "plan_feature", itemId: thing.itemId };
    case "change_request":
      return { kind: "change_request", itemId: thing.itemId };
    case "run":
      return { kind: "run", runId: thing.runId };
    case "merge":
      return { kind: "merge", itemId: thing.itemId };
    case "conflicts":
      return { kind: "conflicts" };
    case "drift":
      return { kind: "drift", checkId: thing.checkId };
    default:
      return null;
  }
}

const STEP = 0.03;

export function Side({
  thing,
  name,
  fact,
  share,
  onShare,
  canGoBack,
  onBack,
  clicked,
  onOpenTab,
  onClose,
  pager,
  agent,
  onAsk,
  children,
}: {
  thing: SideThing;
  name: string;
  /** One muted fact beside the name. */
  fact?: string | null;
  share: number;
  onShare: (share: number) => void;
  canGoBack: boolean;
  onBack: () => void;
  /** The last button that the author clicked, for an engine that gives it no focus. */
  clicked?: RefObject<HTMLElement | null>;
  /** Absent where the thing has no tab. */
  onOpenTab?: () => void;
  /** `stop`: the stop of the project line that opened the side, or null (DSD-FR-FXZT). */
  onClose: (stop: string | null) => void;
  /** DSD-FR-UVLB: `1 of 2` with the way to the other documents. */
  pager?: ReactNode;
  /** The nickname of the agent, for **Ask**. */
  agent: string;
  /** DSD-FR-NELW: a selection of text becomes the subject of the next message. */
  onAsk: (text: string) => void;
  /** The content of a thing that is no Factory tab. */
  children?: ReactNode;
}) {
  const root = useRef<HTMLElement>(null);
  // Read before the content mounts, because the content can take the focus.
  const [opened] = useState(() => document.activeElement);
  const opener = useRef<HTMLElement | null>(null);
  // DSD-FR-FXZT: the focus goes back to where the side was opened.
  useEffect(() => {
    opener.current = opened instanceof HTMLElement && opened !== document.body ? opened : (clicked?.current ?? null);
    return () => {
      const back = opener.current;
      if (back?.isConnected && (document.activeElement === document.body || document.activeElement === null)) back.focus();
    };
    // The opener is the one of the moment when the side opened.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  // DPR-FR-FHLS: a row that opened another thing is gone with its focus, so the side keeps the keys.
  const inside = useRef(false);
  useEffect(() => {
    const note = (e: FocusEvent) => {
      inside.current = root.current?.contains(e.target as Node) ?? false;
    };
    document.addEventListener("focusin", note);
    return () => document.removeEventListener("focusin", note);
  }, []);
  useEffect(() => {
    if (inside.current && document.activeElement === document.body) root.current?.focus({ preventScroll: true });
  }, [thing]);
  useEffect(() => logDebug(["frontend"], "dashboard side shows", { kind: thing.kind }), [thing.kind]);

  const drag = useCallback(
    (e: PointerEvent<HTMLDivElement>) => {
      const bounds = root.current?.parentElement?.getBoundingClientRect();
      if (!bounds || bounds.width === 0) return;
      e.preventDefault();
      const handle = e.currentTarget;
      handle.setPointerCapture?.(e.pointerId);
      const move = (ev: globalThis.PointerEvent) => onShare((bounds.right - ev.clientX) / bounds.width);
      const stop = () => {
        handle.removeEventListener("pointermove", move);
        handle.removeEventListener("pointerup", stop);
        handle.removeEventListener("pointercancel", stop);
      };
      handle.addEventListener("pointermove", move);
      handle.addEventListener("pointerup", stop);
      handle.addEventListener("pointercancel", stop);
    },
    [onShare],
  );
  const onSplitKey = (e: KeyboardEvent) => {
    if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return;
    e.preventDefault();
    onShare(share + (e.key === "ArrowLeft" ? STEP : -STEP));
  };

  const tab = tabOf(thing);
  const close = () => onClose(opener.current?.dataset.stop ?? null);
  // AFT-FR-CUPL: what the lists of the side showed, until the side closes.
  const [memory] = useState(() => new Map<string, unknown>());
  const body = useRef<HTMLDivElement>(null);
  const list = thing.kind === "features" || thing.kind === "queue" ? `scroll:${thing.kind}` : null;
  useLayoutEffect(() => {
    if (body.current) body.current.scrollTop = (list && (memory.get(list) as number | undefined)) || 0;
  }, [list, memory]);
  return (
    <aside
      ref={root}
      className="dash-side"
      tabIndex={-1}
      aria-label={name}
      style={{ flexBasis: `${share * 100}%` }}
      data-testid="dashboard-side"
      data-kind={thing.kind}
      onKeyDown={(e) => {
        if (e.key !== "Escape" || e.defaultPrevented) return;
        e.stopPropagation();
        close();
      }}
    >
      <div
        className="dash-side__split"
        role="separator"
        aria-orientation="vertical"
        aria-label="Width of the side"
        aria-valuemin={Math.round(MIN_SIDE_SHARE * 100)}
        aria-valuemax={Math.round(MAX_SIDE_SHARE * 100)}
        aria-valuenow={Math.round(share * 100)}
        tabIndex={0}
        onPointerDown={drag}
        onKeyDown={onSplitKey}
      />
      <header className="dash-side__head">
        {canGoBack && (
          <button type="button" className="btn btn--ghost btn--icon-sm" aria-label="Back" title="Back" onClick={onBack}>
            <Icon.CaretLeft size={14} />
          </button>
        )}
        <h2 className="dash-side__title" title={name}>{name}</h2>
        {fact && <span className="dash-side__fact">{fact}</span>}
        <span className="dash-side__space" />
        {pager}
        {onOpenTab && (
          <button type="button" className="btn btn--ghost btn--icon-sm" aria-label="Open in a tab" title="Open in a tab" onClick={onOpenTab}>
            <Icon.ExternalLink size={14} />
          </button>
        )}
        <button type="button" className="btn btn--ghost btn--icon-sm" aria-label="Close" title="Close" data-testid="side-close" onClick={close}>
          <Icon.X size={14} />
        </button>
      </header>
      <div
        ref={body}
        className="dash-side__body"
        onScroll={(e) => {
          if (list) memory.set(list, e.currentTarget.scrollTop);
        }}
      >
        <SideMemory value={memory}>
          {/* The conflicts get the composer of this conversation, so they are no copy of the tab. */}
          {thing.kind === "document" || thing.kind === "conflicts" ? (
            children
          ) : (
            <AskSelection agent={agent} onAsk={onAsk}>
              {/* The page of a drift check gets the composer of this conversation too. */}
              {tab && thing.kind !== "drift" ? (
                <EmbeddedSurface value={true}>
                  <FactoryTabSurface key={`${thing.kind}:${"itemId" in thing ? thing.itemId : ""}`} target={tab} />
                </EmbeddedSurface>
              ) : (
                children
              )}
            </AskSelection>
          )}
        </SideMemory>
      </div>
    </aside>
  );
}
