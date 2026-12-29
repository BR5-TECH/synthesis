import { isImeComposing } from "../imeComposition";
import {
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";

/**
 * The model selector of both AI integration levels —
 * `specifications/ui/AII-ai-integrations.md` AII-FR-36 .. AII-FR-40.
 *
 * A selector the section renders itself rather than a native one, because a
 * provider may offer hundreds of models and a native `<select>` offers no way
 * to reach one but scrolling. It opens into a panel carrying a filter box above
 * its options, and it is deliberately the *same* control in both levels: a list
 * of five and a list of hundreds are the same problem once one of them grows,
 * and nothing about choosing a model should have to be learned twice.
 *
 * Three properties shape it:
 *
 * - **Filtering is local** (AII-FR-36, non-functional). Typing narrows options
 *   the record already carries. No operation and no request is issued, so a
 *   catalogue of hundreds stays responsive to every keystroke offline.
 * - **The filter is not state about anything** (AII-FR-36). It is discarded when
 *   the panel closes, so the selector always reopens showing everything.
 * - **The keyboard is sufficient on its own** (AII-FR-40). Arrows move the
 *   highlight, Enter commits it, Escape closes without changing the selection,
 *   and focus returns to the selector either way.
 */

export interface FilterableOption {
  id: string;
  label: string;
  /**
   * An option the list shows but will not commit. Offered rather than omitted,
   * so a caller whose rules make some choices illegal can say *which* and *why*
   * instead of leaving the author to wonder where an option went — the Tasks
   * panel's Move to Folder… lists every folder this way, marking the ones a
   * move would be refused on (`DRP-tasks-panel.md` DRP-FR-28).
   */
  disabled?: boolean;
  /** Why the option is unavailable, rendered beside its label. */
  hint?: string;
  /**
   * Secondary text rendered beside the label, such as a parent issue's Type
   * and milestone (`NAW-new-artifact.md` NAW-FR-YLKD).
   */
  detail?: string;
  /**
   * A depth the row shows, such as the level of a heading in the table of
   * contents (`EDT-editor.md` EDT-FR-PNGU). The row carries it as
   * `data-level`, and the caller's styles indent and size it.
   */
  level?: number;
  /** The tooltip of the row. Without it the row shows `hint` as its tooltip. */
  title?: string;
  /** The accessible name of the row, where the label alone says too little. */
  ariaLabel?: string;
}

export interface FilterableSelectProps {
  /**
   * The options to offer, already including the default entry that means
   * "whatever the provider or backend itself would pick". It is one of the
   * options rather than a special case, so AII-FR-37's matching applies to it
   * uniformly — an empty box offers everything, including it.
   */
  options: FilterableOption[];
  /** The selected option's id. The default entry is the empty string. */
  value: string;
  onChange: (id: string) => void;
  /** Accessible name, e.g. "Model". */
  label: string;
  disabled?: boolean;
  /** Distinguishes the two levels' selectors in tests. */
  testId?: string;
  /** Replaces `matchesOption` where a caller matches on other terms. */
  matches?: (option: FilterableOption, filter: string) => boolean;
  /** The row a filter with no match shows. */
  emptyText?: string;
  /** What the resting control shows while nothing is selected. */
  placeholder?: string;
  /**
   * The text a polite status announces each time the filter changes, built
   * from the filter and the count of matches. Without it the count row is
   * shown and not announced.
   */
  announce?: (filter: string, matches: number) => string;
  /**
   * The panel opens as an overlay that stays inside the window: it opens
   * below or above the control, wherever there is room, and shrinks where
   * neither side has room for its full height (NAW-FR-XTGP).
   */
  fitWindow?: boolean;
  /**
   * `onChange` runs also for a pick of the option that is already selected.
   * A caller sets it where a pick has an effect beyond the value, such as the
   * parent combobox, whose pick selects the sub-issue option (NAW-FR-ASYN).
   */
  alwaysNotify?: boolean;
  /**
   * The control is an action menu rather than a field: the trigger is a
   * plain button that shows `content`, such as an icon, and takes `label` as
   * its accessible name and tooltip (`EDT-editor.md` EDT-FR-LGQA,
   * EDT-FR-VUGQ). Without it the trigger shows the selected value.
   */
  trigger?: { content: ReactNode; className: string };
  /**
   * The least width of a `fitWindow` panel, for a trigger narrower than its
   * options, such as an icon button.
   */
  menuWidth?: number;
  /** A class the panel carries in addition to its own, for scoped styles. */
  menuClassName?: string;
  /** A class the root carries in addition to its own, for the row it sits in. */
  className?: string;
  /** Runs each time the panel opens or closes. */
  onOpenChange?: (open: boolean) => void;
  /**
   * A pick returns focus to the trigger. A caller whose pick moves focus to
   * a different surface sets it to false (EDT-FR-YSJX). Escape returns focus
   * all the same.
   */
  returnFocus?: boolean;
}

/** NAW-FR-XTGP: the room the panel leaves to the window's edge. */
const WINDOW_MARGIN = 8;
/** The gap between the control and the panel. */
const MENU_GAP = 4;

export interface MenuPlacement {
  /** The panel opens above the control. */
  above: boolean;
  /** The panel's top edge (below) or bottom edge (above), in window pixels. */
  edge: number;
  left: number;
  width: number;
  maxHeight: number;
}

/**
 * NAW-FR-XTGP: where an overlay panel of `natural` height goes for a control
 * at `anchor` in a window of `viewport`. It opens below where its full height
 * fits there, or where below has at least as much room as above; otherwise
 * above. Its height never exceeds the room on its side, so it never leaves the
 * window. Pure, so the rule is testable without layout.
 */
export function menuPlacement(
  anchor: { top: number; bottom: number; left: number; width: number },
  viewport: { width: number; height: number },
  natural: number,
  minWidth = 0,
): MenuPlacement {
  const below = Math.max(0, viewport.height - anchor.bottom - MENU_GAP - WINDOW_MARGIN);
  const aboveRoom = Math.max(0, anchor.top - MENU_GAP - WINDOW_MARGIN);
  const above = natural > below && aboveRoom > below;
  const room = above ? aboveRoom : below;
  const width = Math.min(
    Math.max(anchor.width, minWidth),
    Math.max(0, viewport.width - 2 * WINDOW_MARGIN),
  );
  const left = Math.min(
    Math.max(anchor.left, WINDOW_MARGIN),
    Math.max(WINDOW_MARGIN, viewport.width - WINDOW_MARGIN - width),
  );
  return {
    above,
    edge: above
      ? viewport.height - anchor.top + MENU_GAP
      : anchor.bottom + MENU_GAP,
    left,
    width,
    maxHeight: Math.min(natural, room),
  };
}

/**
 * AII-FR-37: case-insensitive substring over the option's label *and* its
 * identifier, anchored at neither.
 *
 * Matching the id as well as the label is what makes a provider-qualified model
 * reachable by the half of its name the author remembers — typing `opus` finds
 * `anthropic/claude-opus-5` whether the label carries the vendor or not.
 *
 * Pure and exported so the rule is testable without rendering.
 */
export function matchesOption(option: FilterableOption, filter: string): boolean {
  const needle = filter.trim().toLowerCase();
  if (!needle) return true;
  return (
    option.label.toLowerCase().includes(needle) ||
    option.id.toLowerCase().includes(needle)
  );
}

export function FilterableSelect({
  options,
  value,
  onChange,
  label,
  disabled,
  testId,
  matches = matchesOption,
  emptyText = "Nothing matches that.",
  placeholder = "Nothing selected",
  announce,
  fitWindow = false,
  alwaysNotify = false,
  trigger,
  menuWidth = 0,
  menuClassName,
  className,
  onOpenChange,
  returnFocus = true,
}: FilterableSelectProps) {
  const [open, setOpenState] = useState(false);
  // The caller hears of the change in the same event, so a caller that reads
  // its options only while the panel is open renders them in the same pass.
  const setOpen = (next: boolean) => {
    setOpenState(next);
    onOpenChange?.(next);
  };
  const [filter, setFilter] = useState("");
  /**
   * The id of the highlighted option (AII-FR-SSVL). An id and not an index, so
   * the highlight moves with its option when the list changes. null means the
   * first selectable option.
   */
  const [highlightId, setHighlightId] = useState<string | null>(null);
  const rootRef = useRef<HTMLDivElement | null>(null);
  const filterRef = useRef<HTMLInputElement | null>(null);
  const buttonRef = useRef<HTMLButtonElement | null>(null);
  const menuRef = useRef<HTMLDivElement | null>(null);
  const [placement, setPlacement] = useState<MenuPlacement | null>(null);

  const shown = useMemo(
    () => options.filter((o) => matches(o, filter)),
    [options, filter, matches],
  );

  // An option that left the list, or that the caller marked unavailable, gives
  // the highlight to the first selectable one.
  const kept = shown.findIndex((o) => o.id === highlightId && !o.disabled);
  /** Index into the *filtered* list, which is what the arrows walk. */
  const highlight =
    kept !== -1 ? kept : Math.max(0, shown.findIndex((o) => !o.disabled));
  const shownHighlightId = shown[highlight]?.id ?? null;
  // Hold the option that shows the highlight, also one that no key or pointer
  // chose. Thus the next change of the list does not move the highlight, and an
  // option that comes back does not take it again.
  if (open && shownHighlightId !== highlightId) setHighlightId(shownHighlightId);

  // NAW-FR-XTGP: measured before paint, and again when the window resizes or
  // anything scrolls, so the panel never shows outside the window.
  useLayoutEffect(() => {
    if (!open || !fitWindow) {
      setPlacement(null);
      return;
    }
    const place = () => {
      const button = buttonRef.current;
      const menu = menuRef.current;
      if (!button || !menu) return;
      const rect = button.getBoundingClientRect();
      setPlacement(
        menuPlacement(
          { top: rect.top, bottom: rect.bottom, left: rect.left, width: rect.width },
          { width: window.innerWidth, height: window.innerHeight },
          menu.scrollHeight,
          menuWidth,
        ),
      );
    };
    place();
    // A scroll of the panel's own list moves nothing it is placed against.
    const onScroll = (e: Event) => {
      if (menuRef.current?.contains(e.target as Node)) return;
      place();
    };
    window.addEventListener("resize", place);
    window.addEventListener("scroll", onScroll, true);
    return () => {
      window.removeEventListener("resize", place);
      window.removeEventListener("scroll", onScroll, true);
    };
  }, [open, fitWindow, menuWidth]);

  const selected = options.find((o) => o.id === value) ?? null;

  // AII-FR-36: the box takes focus on open, so a model is reached by typing
  // rather than by first clicking into the field.
  useEffect(() => {
    // The panel must not scroll the surface it opens over: a scroll under the
    // pointer can take the first click on an option away (EDT-FR-YSJX).
    if (open) filterRef.current?.focus({ preventScroll: true });
  }, [open]);

  const close = (restoreFocus: boolean) => {
    setOpen(false);
    // AII-FR-36: what was typed is discarded, so the selector reopens showing
    // everything the record offers rather than a stale narrowing.
    setFilter("");
    setHighlightId(null);
    if (restoreFocus) buttonRef.current?.focus();
  };

  // A control that stops accepting input closes the panel it can no longer
  // act on.
  useEffect(() => {
    if (disabled && open) close(false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [disabled, open]);

  // Dismiss on outside click, like every other dropdown in the application.
  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      if (rootRef.current && !rootRef.current.contains(e.target as Node)) {
        close(false);
      }
    };
    document.addEventListener("mousedown", onDown);
    return () => document.removeEventListener("mousedown", onDown);
  }, [open]);

  const commit = (id: string) => {
    if (options.find((o) => o.id === id)?.disabled) return;
    close(returnFocus);
    // A re-pick of what is already selected is not a change, and invoking for
    // it would spend a round trip to store what is already stored. A caller
    // that sets `alwaysNotify` gets the pick all the same.
    if (alwaysNotify || id !== value) onChange(id);
  };

  /**
   * The next selectable index in `direction`, stepping over anything the caller
   * marked unavailable. An arrow that parked on an option Enter then refused
   * would be a dead end the author has no way to read.
   */
  const step = (from: number, direction: 1 | -1): number => {
    if (shown.length === 0) return 0;
    for (let i = 1; i <= shown.length; i += 1) {
      const at = (from + direction * i + shown.length * i) % shown.length;
      if (!shown[at].disabled) return at;
    }
    return from;
  };

  /**
   * AII-FR-40. The handler lives on the filter box because that is what holds
   * focus while the panel is open, so the arrows never fight the caret for the
   * key press — left and right still move within the text.
   */
  const onKeyDown = (e: React.KeyboardEvent) => {
    // SNV-FR-PZJJ: Enter and Escape that end an IME composition in the
    // filter belong to the composition.
    if ((e.key === "Enter" || e.key === "Escape") && isImeComposing(e)) return;
    switch (e.key) {
      case "ArrowDown":
        e.preventDefault();
        setHighlightId(shown[step(highlight, 1)]?.id ?? null);
        break;
      case "ArrowUp":
        e.preventDefault();
        setHighlightId(shown[step(highlight, -1)]?.id ?? null);
        break;
      case "Enter": {
        e.preventDefault();
        // AII-FR-39: nothing is selectable while the filter matches nothing.
        const option = shown[highlight];
        if (option) commit(option.id);
        break;
      }
      case "Escape":
        e.preventDefault();
        // The open list owns the key. Without this the press also reaches
        // whatever surface the selector sits in — a dialog's own Escape
        // handler, say — and one press closes both, losing the author's place.
        // It has to be `stopPropagation` on the synthetic event rather than a
        // check the outer handler makes: React flushes this update
        // synchronously, so by the time a `window` listener runs the list is
        // already gone and there is nothing left for it to detect.
        e.stopPropagation();
        // AII-FR-40: the selection is left exactly as it was.
        close(true);
        break;
    }
  };

  const listboxId = testId ? `${testId}-listbox` : undefined;
  /**
   * The highlighted option's element id, which is what lets a screen reader
   * announce what the arrow keys are moving over. Without it the panel is
   * operable but silent, and AII-FR-40's keyboard path would be usable only by
   * someone who can see the highlight.
   */
  const optionDomId = (index: number) =>
    listboxId ? `${listboxId}-opt-${index}` : undefined;
  const activeDescendant =
    shown.length > 0 ? optionDomId(highlight) : undefined;

  return (
    <div ref={rootRef} className={className ? `fsel ${className}` : "fsel"}>
      {trigger ? (
        <button
          ref={buttonRef}
          type="button"
          className={trigger.className}
          aria-expanded={open}
          aria-haspopup="listbox"
          aria-controls={open ? listboxId : undefined}
          aria-label={label}
          title={label}
          data-active={open}
          disabled={disabled}
          data-testid={testId}
          onClick={() => (open ? close(true) : setOpen(true))}
        >
          {trigger.content}
        </button>
      ) : (
        <button
          ref={buttonRef}
          type="button"
          className="input fsel__trigger"
          role="combobox"
          aria-expanded={open}
          aria-haspopup="listbox"
          aria-controls={open ? listboxId : undefined}
          aria-label={label}
          disabled={disabled}
          data-testid={testId}
          onClick={() => (open ? close(true) : setOpen(true))}
        >
          <span
            className={
              selected ? "fsel__value" : "fsel__value fsel__value--placeholder"
            }
          >
            {selected?.label ?? placeholder}
          </span>
          <span aria-hidden="true" className="fsel__caret">
            ▾
          </span>
        </button>
      )}

      {open && (
        // `.menu` is what makes this an opaque elevated surface rather than a
        // transparent one over the rows beneath.
        <div
          ref={menuRef}
          className={[
            "fsel__menu",
            fitWindow ? "fsel__menu--fit" : null,
            "menu",
            menuClassName ?? null,
          ]
            .filter(Boolean)
            .join(" ")}
          data-testid={testId ? `${testId}-menu` : undefined}
          data-placement={placement ? (placement.above ? "above" : "below") : undefined}
          // Focus stays in the filter box while the panel is open, so a press
          // on the count row or the empty row never leaves Escape to the
          // surface around the selector (NAW-FR-VJRW).
          onMouseDown={(e) => {
            if (e.target !== filterRef.current) e.preventDefault();
          }}
          style={
            placement
              ? {
                  left: placement.left,
                  width: placement.width,
                  maxHeight: placement.maxHeight,
                  ...(placement.above
                    ? { bottom: placement.edge, top: "auto" }
                    : { top: placement.edge, bottom: "auto" }),
                }
              : undefined
          }
        >
          <div className="fsel__filter">
            <input
              ref={filterRef}
              className="input"
              type="text"
              value={filter}
              role="combobox"
              aria-expanded="true"
              aria-controls={listboxId}
              aria-activedescendant={activeDescendant}
              aria-label={`Filter ${label.toLowerCase()}`}
              data-testid={testId ? `${testId}-filter` : undefined}
              placeholder="Filter…"
              onChange={(e) => {
                setFilter(e.target.value);
                setHighlightId(null);
              }}
              onKeyDown={onKeyDown}
            />
          </div>

          <div
            id={listboxId}
            className="fsel__list"
            role="listbox"
            aria-label={label}
          >
            {/* AII-FR-39: a first-class row, not an empty panel. */}
            {shown.length === 0 && (
              <div
                className="fsel__empty"
                data-testid={testId ? `${testId}-empty` : undefined}
              >
                {emptyText}
              </div>
            )}
            {shown.map((option, index) => (
              <div
                key={option.id}
                id={optionDomId(index)}
                className={
                  option.disabled ? "fsel__option fsel__option--off" : "fsel__option"
                }
                role="option"
                aria-selected={option.id === value}
                aria-disabled={option.disabled || undefined}
                title={option.title ?? option.hint}
                aria-label={option.ariaLabel}
                data-level={option.level}
                data-highlighted={index === highlight}
                data-selected={option.id === value}
                data-testid={testId ? `${testId}-option-${option.id}` : undefined}
                // The highlight has to survive the press: a mousedown that moved
                // focus off the filter box would close the panel before the
                // click that selects ever lands.
                onMouseDown={(e) => e.preventDefault()}
                // A move and not an enter: a list that changes below a pointer
                // at rest enters a new row, and must not move the highlight.
                onMouseMove={() => !option.disabled && setHighlightId(option.id)}
                onClick={() => commit(option.id)}
              >
                <span className="fsel__option-label">{option.label}</span>
                {option.detail && (
                  <span className="fsel__option-detail">{option.detail}</span>
                )}
                {/* Why it cannot be chosen, beside it rather than in a tooltip
                    alone: an option offered without a reason reads as a bug. */}
                {option.hint && <span className="fsel__option-hint">{option.hint}</span>}
              </div>
            ))}
          </div>

          {/* AII-FR-38: a filter narrowing hundreds to a handful says what it
              did, rather than leaving the author to guess whether the rest
              still exist. */}
          <div
            className="fsel__count"
            data-testid={testId ? `${testId}-count` : undefined}
            role={announce ? "status" : undefined}
            aria-live={announce ? "polite" : undefined}
          >
            {announce
              ? announce(filter, shown.length)
              : `${shown.length} of ${options.length} shown`}
          </div>
        </div>
      )}
    </div>
  );
}
