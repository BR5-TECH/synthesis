/**
 * SCH-FR-01: the universal search input of the top chrome, with its query-mode
 * toggles (SCH-FR-12) and the overlay it opens (SCH-FR-02).
 *
 * The shell owns whether the overlay is open, because the key of SCH-FR-BMTH and
 * every other floating overlay close and open it (SNV-FR-56). This component
 * owns the query, the active mode, the overlay's capped search, and where the
 * keyboard focus goes in the search region.
 */
import { useEffect, useMemo, useRef, useState } from "react";
import { Icon } from "./icons";
import { SearchOverlay, focusFirstResult } from "./SearchOverlay";
import { useSearch } from "../hooks/useSearch";
import { QUERY_MODES, useSearchQueryMode } from "../hooks/useSearchQueryMode";
import { isImeComposing } from "../imeComposition";
import { isMacPlatform } from "../platform";
import { commandHint } from "../shortcutHint";
import { publishConversationSearch, requestDashboardAsk } from "../state/dashboardRequests";
import type { SearchHit, SearchMode } from "../types";

interface TopChromeSearchProps {
  searchOpen: boolean;
  setSearchOpen: (open: boolean) => void;
  // SCH-FR-08: open a Search results tab over this query and mode, dispatching
  // its own `scope = full` search.
  onOpenSearchResults: (query: string, mode: SearchMode) => void;
  // SCH-FR-09: follow an overlay result to its surface.
  onActivateSearchHit: (hit: SearchHit) => void;
}

export function TopChromeSearch({
  searchOpen,
  setSearchOpen,
  onOpenSearchResults,
  onActivateSearchHit,
}: TopChromeSearchProps) {
  // SCH-FR-12 / SCH-FR-13: the active query mode, user-global and persisted.
  const { mode, selectMode } = useSearchQueryMode();
  const [query, setQuery] = useState("");
  /**
   * SCH-FR-18 / SCH-FR-20: the overlay's own capped search. `enabled` is the
   * overlay's open state, so dismissing it cancels exactly this search — the
   * Search results tab mounts its own hook and keeps sweeping (SCH-FR-18, SCH-FR-20).
   */
  const search = useSearch({
    query,
    mode,
    scope: "capped",
    enabled: searchOpen,
  });

  // SCH-FR-08: Enter, and the "View all results" button, both open the tab over
  // the current query and mode, and dismiss the overlay (SCH-FR-07).
  const openFullResults = () => {
    if (query.trim().length === 0) return;
    onOpenSearchResults(query, mode);
    setSearchOpen(false);
  };

  /** SCH-FR-XNFR: ask the query on the Dashboard. An empty query asks nothing. */
  const ask = () => {
    if (query.trim().length === 0) return;
    setSearchOpen(false);
    requestDashboardAsk(query);
  };

  // TLN-FR-QTYX: the timeline of the Dashboard dims its other marks while the
  // overlay is open with a query.
  const messages = useMemo(() => {
    const found = search.hits.filter((h) => h.group === "conversation");
    return { commentIds: found.map((h) => h.commentId ?? h.id), times: found.flatMap((h) => (h.at ? [h.at] : [])) };
  }, [search.hits]);
  // Until the first answer of a query, nothing is known, so nothing is dimmed.
  const answered = search.ended || search.hits.length > 0;
  const asked = searchOpen && answered ? query.trim() : "";
  useEffect(() => {
    publishConversationSearch(asked === "" ? null : { query: asked, ...messages });
  }, [asked, messages]);
  useEffect(() => () => publishConversationSearch(null), []);

  // SCH-FR-07: a pointer-down anywhere outside both the search input and the
  // overlay dismisses the overlay. The ref wraps both regions, so a click that
  // lands inside either — a result, a group collapse, the "View all results"
  // button, the input itself — is "inside" and keeps the overlay open.
  const searchRef = useRef<HTMLDivElement>(null);
  const searchInputRef = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (!searchOpen) return;
    const onDown = (e: MouseEvent) => {
      if (searchRef.current && !searchRef.current.contains(e.target as Node)) {
        setSearchOpen(false);
      }
    };
    // SCH-FR-07: the window itself losing focus (switching to another app,
    // ⌘-Tab) dismisses the overlay. The input's blur carries a null
    // relatedTarget in that case, so window focus loss is handled here rather
    // than in the input's onBlur guard.
    const onWindowBlur = () => setSearchOpen(false);
    document.addEventListener("mousedown", onDown);
    window.addEventListener("blur", onWindowBlur);
    return () => {
      document.removeEventListener("mousedown", onDown);
      window.removeEventListener("blur", onWindowBlur);
    };
  }, [searchOpen, setSearchOpen]);

  // SCH-FR-PGIB: an overlay that opens by the key of SCH-FR-BMTH puts the focus
  // in the input, so the typed text goes into the query and not into the
  // surface that had the focus (an Editor tab, for example).
  useEffect(() => {
    if (!searchOpen) return;
    const input = searchInputRef.current;
    if (input && document.activeElement !== input) input.focus();
  }, [searchOpen]);

  return (
    <div style={{ position: "relative" }} ref={searchRef}>
      <div
        className="search-input"
        onClick={() => {
          // SCH-FR-PGIB: a click anywhere in the box (its padding, the icon,
          // the hint) puts the focus in the input, also while the overlay is
          // already open.
          setSearchOpen(true);
          searchInputRef.current?.focus();
        }}
      >
        <Icon.Search size={12} />
        {/* SCH-FR-12: the four query-mode toggles sit INSIDE the input at its
            leading edge, ahead of the text caret, with exactly one active.
            Activating one deactivates the other three; there is no state in
            which none is active. */}
        <div
          role="radiogroup"
          aria-label="Query mode"
          data-testid="query-mode-toggles"
          className="search-input__modes"
        >
          {QUERY_MODES.map((option) => (
            <button
              key={option.value}
              type="button"
              role="radio"
              aria-checked={mode === option.value}
              // The glyph alone says nothing, so the accessible name carries
              // the mode and its effect — the same thing the visible tooltip
              // below shows on hover and on keyboard focus.
              aria-label={`${option.title} — ${option.description}`}
              className="search-input__mode"
              data-active={mode === option.value}
              // The toggles live inside the input's region, so clicking one
              // must not bubble up and re-open the overlay behaviour of the
              // wrapper before the mode change is applied.
              onClick={(e) => {
                e.stopPropagation();
                selectMode(option.value);
                searchInputRef.current?.focus();
              }}
            >
              {option.label}
              {/* A real tooltip rather than the native `title`, which takes a
                  second to appear, never shows on keyboard focus, and cannot
                  hold two lines. `aria-hidden` because the button's own label
                  already carries this text to assistive tech. */}
              <span className="search-input__tip" aria-hidden="true">
                <strong>{option.title}</strong>
                {option.description}
              </span>
            </button>
          ))}
        </div>
        {/* SCH-FR-01: a placeholder is not a name, so the universal search
            input names itself for assistive tech. */}
        <input
          ref={searchInputRef}
          aria-label="Search"
          placeholder="Search artifacts, flows, runs…"
          value={query}
          onChange={(e) => {
            setQuery(e.target.value);
            setSearchOpen(true);
          }}
          onKeyDown={(e) => {
            // SNV-FR-PZJJ: a key that ends an IME composition is the
            // composition's own.
            if (isImeComposing(e)) return;
            // SCH-FR-MWBM: Down moves the focus to the overlay's first result.
            if (e.key === "ArrowDown" && searchOpen) {
              const overlay = searchRef.current?.querySelector<HTMLElement>(".search-overlay");
              if (overlay && focusFirstResult(overlay)) e.preventDefault();
              return;
            }
            // SCH-FR-08: submitting the query opens the Search results tab.
            if (e.key === "Enter") {
              e.preventDefault();
              // SCH-FR-XNFR: with the command modifier, Enter asks the agent.
              if (isMacPlatform() ? e.metaKey : e.ctrlKey) ask();
              else openFullResults();
            }
          }}
          onFocus={() => setSearchOpen(true)}
          // SCH-FR-07: the input losing keyboard focus to a control outside
          // the search region dismisses the overlay. Guarding on a
          // relatedTarget outside the ref keeps it open when focus moves to
          // an in-overlay control (e.g. a group header or a result) and avoids
          // the blur-vs-click race for a click that lands on no focusable
          // control (relatedTarget null), whose dismissal is governed by the
          // outside-pointer rule.
          onBlur={(e) => {
            const next = e.relatedTarget as Node | null;
            if (next && searchRef.current && !searchRef.current.contains(next)) {
              setSearchOpen(false);
            }
          }}
        />
        {/* SNV-FR-OBPP / SCH-FR-BMTH: the key in the form of the platform. */}
        <kbd>{commandHint("K")}</kbd>
      </div>
      {searchOpen && (
        <SearchOverlay
          inputRef={searchInputRef}
          onClose={() => setSearchOpen(false)}
          onOpenFullResults={openFullResults}
          hits={search.hits}
          running={search.running}
          ended={search.ended}
          error={search.error}
          hasQuery={query.trim().length > 0}
          ticketIndex={search.ticketIndex}
          onActivate={onActivateSearchHit}
          query={query}
          onAsk={ask}
        />
      )}
    </div>
  );
}
