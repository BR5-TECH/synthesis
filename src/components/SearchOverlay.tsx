import { useEffect } from "react";
import type { KeyboardEvent as ReactKeyboardEvent, RefObject } from "react";
import { Icon } from "./icons";
import { SearchResultList } from "./SearchResultList";
import { commandHint } from "../shortcutHint";
import { useDefaultAgentName } from "../state/defaultAgentName";
import { isImeComposing } from "../imeComposition";
import type { SearchHit, TicketIndexGap } from "../types";

/** SCH-FR-MWBM: the results the arrow keys move between, in the order shown. */
function shownResults(overlay: HTMLElement): HTMLElement[] {
  return Array.from(overlay.querySelectorAll<HTMLElement>(".search-result"));
}

/**
 * SCH-FR-MWBM: put the focus on the first result of the overlay. Returns false
 * when the overlay shows no result, so the key stays with the input.
 */
export function focusFirstResult(overlay: HTMLElement): boolean {
  const first = shownResults(overlay)[0];
  if (!first) return false;
  first.focus();
  return true;
}

interface SearchOverlayProps {
  onClose: () => void;
  onOpenFullResults: () => void;
  // The host's search input, so Escape can return focus to it (SCH-FR-07 /
  // SCH-FR-07) even when focus has moved onto a control inside the overlay.
  inputRef: RefObject<HTMLInputElement | null>;
  /** The streamed result set, already ordered by `ordinal` (SCH-FR-16). */
  hits: SearchHit[];
  running: boolean;
  ended: boolean;
  error: string | null;
  hasQuery: boolean;
  /** SCH-FR-LJOM: the gap of the ticket index, or null. */
  ticketIndex: TicketIndexGap | null;
  /** SCH-FR-09: follow a result to its surface. Dismisses the overlay. */
  onActivate: (hit: SearchHit) => void;
  /** SCH-FR-XNFR: the text that the Ask row asks, as the author typed it. */
  query: string;
  /** SCH-FR-XNFR: ask the query on the Dashboard. Dismisses the overlay. */
  onAsk: () => void;
}

/**
 * SCH-FR-02: the lightweight overlay below the search input — a fast
 * jump-to-result over the *capped* search the input dispatches (SCH-FR-18).
 *
 * It owns no search of its own: the host mounts the hook, so the query, the
 * active mode and the streamed hits are the same ones the input is showing, and
 * dismissal cancels exactly this search and not the full results tab's
 * (SCH-FR-20).
 */
export function SearchOverlay({
  onClose,
  onOpenFullResults,
  inputRef,
  hits,
  running,
  ended,
  error,
  hasQuery,
  ticketIndex,
  onActivate,
  query,
  onAsk,
}: SearchOverlayProps) {
  const agentName = useDefaultAgentName();
  // SCH-FR-07: Escape closes the overlay and focus returns to the
  // search input. Outside-pointer dismissal is owned by the host (TopChrome),
  // which knows the bounds of both the input and the overlay.
  useEffect(() => {
    const h = (e: KeyboardEvent) => {
      // SNV-FR-PZJJ: an Escape that drops an IME composition closes nothing.
      if (e.key === "Escape" && !isImeComposing(e)) {
        inputRef.current?.focus();
        onClose();
      }
    };
    window.addEventListener("keydown", h);
    return () => window.removeEventListener("keydown", h);
  }, [onClose, inputRef]);

  /**
   * SCH-FR-MWBM: Down and Up on a result move the focus to the next and the
   * previous result shown. A group header and the rows of a collapsed group
   * are not results, so the keys pass them. Up on the first result gives the
   * focus back to the input. Enter on a result is the result's own (SCH-FR-09).
   */
  const onResultKey = (e: ReactKeyboardEvent<HTMLDivElement>) => {
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    const target = e.target as HTMLElement;
    if (!target.classList.contains("search-result")) return;
    const results = shownResults(e.currentTarget);
    const at = results.indexOf(target);
    if (at < 0) return;
    e.preventDefault();
    if (e.key === "ArrowDown") {
      results[at + 1]?.focus();
    } else if (at === 0) {
      inputRef.current?.focus();
    } else {
      results[at - 1].focus();
    }
  };

  return (
    <div className="search-overlay" data-floating-overlay="" onKeyDown={onResultKey}>
      <div style={{ flex: 1, overflow: "auto" }}>
        <SearchResultList
          hits={hits}
          running={running}
          ended={ended}
          error={error}
          hasQuery={hasQuery}
          ticketIndex={ticketIndex}
          // SCH-FR-07: selecting a result dismisses the overlay.
          onActivate={(hit) => {
            onActivate(hit);
            onClose();
          }}
        />
      </div>
      {/* SCH-FR-XNFR: the last row. It stands outside the scroller, so it is in
          view with any number of results. An empty query asks nothing. */}
      {hasQuery && (
        <button type="button" className="search-ask" data-testid="search-ask" onClick={onAsk}>
          <Icon.Comment size={13} />
          <span className="search-ask__agent">Ask {agentName}</span>{" "}
          <span className="search-ask__query">{query.trim()}</span>
          <kbd aria-hidden="true">{commandHint("↵")}</kbd>
        </button>
      )}
      <div className="search-footer">
        <kbd>↑</kbd>
        <kbd>↓</kbd> navigate
        <kbd>↵</kbd> open
        <kbd>Esc</kbd> close
        {/* SCH-FR-06: the "View all results" button at the bottom right, which
            opens the full results page (SCH-FR-08) and dismisses the overlay
            (SCH-FR-07). */}
        <button className="btn btn--default btn--sm" onClick={onOpenFullResults}>
          View all results →
        </button>
      </div>
    </div>
  );
}
