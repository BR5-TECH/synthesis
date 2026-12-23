/**
 * MIV-FR-VRXV / MIV-FR-AAXE: the picker of a property. A list of options with
 * an optional filter field. It renders at the end of the document, because the
 * issue view and the canvas clip what they hold, and it stays inside the window.
 */
import { useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type RefObject } from "react";
import { createPortal } from "react-dom";

import { isImeComposing } from "../../../imeComposition";
import { menuPlacement, type MenuPlacement } from "../../FilterableSelect";
import { Icon } from "../../icons";
import type { BoardDot } from "../boardStatus";

export interface PropertyOption {
  id: string;
  label: string;
  selected: boolean;
  dot?: BoardDot;
  /** Quiet text at the trailing edge, for example the address of an item. */
  note?: string;
}

export interface PropertyPickerProps {
  /** The accessible name of the list. */
  label: string;
  /** The control that the picker belongs to. */
  anchor: RefObject<HTMLElement | null>;
  options: readonly PropertyOption[];
  /** MIV-FR-AAXE: the picker takes many values and stays open. */
  multiple?: boolean;
  /** The placeholder of the filter field. Absent, there is no field. */
  filter?: string;
  /** MIV-FR-XAKT: the text of the entry that creates what the filter names, or null for none. */
  createLabel?: (text: string) => string | null;
  onCreate?: (text: string) => void;
  onPick: (option: PropertyOption) => void;
  /** `restoreFocus` is false where the author pressed somewhere else. */
  onClose: (restoreFocus: boolean) => void;
  /** The list is on its way, or could not be read. */
  status?: "loading" | "failed";
  onRetry?: () => void;
}

const MIN_WIDTH = 200;

export function PropertyPicker(props: PropertyPickerProps) {
  const { anchor, options, multiple = false, filter } = props;
  const [text, setText] = useState("");
  const [at, setAt] = useState(() => Math.max(0, options.findIndex((o) => o.selected)));
  const [place, setPlace] = useState<MenuPlacement | null>(null);
  const root = useRef<HTMLDivElement>(null);
  const focusOn = useRef<HTMLElement | null>(null);
  const ids = useId();

  const needle = text.trim().toLowerCase();
  const shown = useMemo(
    () => options.filter((o) => `${o.label} ${o.note ?? ""}`.toLowerCase().includes(needle)),
    [options, needle],
  );
  const create = needle === "" ? null : (props.createLabel?.(text.trim()) ?? null);
  const count = shown.length + (create !== null ? 1 : 0);
  const active = Math.min(at, Math.max(0, count - 1));

  useEffect(() => {
    focusOn.current?.focus({ preventScroll: true });
  }, []);

  const close = useRef(props.onClose);
  close.current = props.onClose;
  useEffect(() => {
    const onDown = (e: PointerEvent) => {
      const target = e.target as Node;
      if (root.current?.contains(target) || anchor.current?.contains(target)) return;
      close.current(false);
    };
    window.addEventListener("pointerdown", onDown, true);
    return () => window.removeEventListener("pointerdown", onDown, true);
  }, [anchor]);

  useLayoutEffect(() => {
    const put = () => {
      const rect = anchor.current?.getBoundingClientRect();
      if (!rect || !root.current) return;
      setPlace(
        menuPlacement(rect, { width: window.innerWidth, height: window.innerHeight }, root.current.scrollHeight + 2, MIN_WIDTH),
      );
    };
    put();
    const onScroll = (e: Event) => {
      if (!root.current?.contains(e.target as Node)) put();
    };
    window.addEventListener("resize", put);
    window.addEventListener("scroll", onScroll, true);
    return () => {
      window.removeEventListener("resize", put);
      window.removeEventListener("scroll", onScroll, true);
    };
  }, [anchor, count, props.status]);

  useEffect(() => {
    root.current?.querySelector('[data-active="true"]')?.scrollIntoView?.({ block: "nearest" });
  }, [active]);

  const choose = (index: number) => {
    const option = shown[index];
    if (option) {
      props.onPick(option);
      if (!multiple) props.onClose(true);
    } else if (create !== null) {
      props.onCreate?.(text.trim());
      setText("");
      setAt(0);
    }
  };

  const onKeyDown = (e: KeyboardEvent) => {
    if (isImeComposing(e)) return;
    // The keys are the picker's: none reaches the view or the canvas behind it.
    e.stopPropagation();
    if (e.key === "Escape") {
      e.preventDefault();
      props.onClose(true);
    } else if (e.key === "Tab") {
      props.onClose(true);
    } else if (e.key === "Enter" || (e.key === " " && filter === undefined)) {
      e.preventDefault();
      choose(active);
    } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      if (count > 0) setAt((active + (e.key === "ArrowDown" ? 1 : count - 1)) % count);
    }
  };

  const optionId = (index: number) => `${ids}-${index}`;
  const listProps = {
    id: `${ids}-list`,
    role: "listbox",
    "aria-label": props.label,
    "aria-multiselectable": multiple || undefined,
  };
  const described = count > 0 ? optionId(active) : undefined;

  return createPortal(
    <div
      ref={root}
      className="menu prop-picker"
      data-testid="property-picker"
      // The canvas reads a press in here as a press on its chrome.
      data-flow-chrome=""
      style={
        place
          ? {
              left: place.left,
              width: place.width,
              maxHeight: place.maxHeight,
              ...(place.above ? { bottom: place.edge } : { top: place.edge }),
            }
          // Not `visibility`: a hidden field cannot take the focus.
            : { opacity: 0 }
      }
      onKeyDown={onKeyDown}
      onPointerDown={(e) => e.stopPropagation()}
      // MIV-FR-AAXE: a press on an option leaves the focus where the keys are read.
      onMouseDown={(e) => {
        if (!(e.target as Element).closest("input, button")) e.preventDefault();
      }}
      onPointerUp={(e) => e.stopPropagation()}
    >
      {filter !== undefined && (
        <input
          ref={(el) => {
            focusOn.current = el;
          }}
          className="input prop-picker__filter"
          role="combobox"
          aria-expanded="true"
          aria-controls={`${ids}-list`}
          aria-activedescendant={described}
          aria-label={filter}
          placeholder={filter}
          value={text}
          onChange={(e) => {
            setText(e.target.value);
            setAt(0);
          }}
        />
      )}
      <div
        {...listProps}
        className="prop-picker__list"
        {...(filter === undefined
          ? {
              tabIndex: 0,
              "aria-activedescendant": described,
              ref: (el: HTMLDivElement | null) => {
                focusOn.current = el;
              },
            }
          : {})}
      >
        {shown.map((option, index) => (
          <div
            key={option.id}
            id={optionId(index)}
            role="option"
            aria-selected={option.selected}
            className="menu-item prop-picker__option"
            data-active={index === active}
            onPointerMove={() => setAt(index)}
            onClick={() => choose(index)}
          >
            {option.dot && <i className="dm-dot" data-s={option.dot} aria-hidden="true" />}
            <span className="prop-picker__label" title={option.label}>
              {option.label}
            </span>
            {option.note && <span className="prop-picker__note">{option.note}</span>}
            <span className="prop-picker__check" aria-hidden="true">
              {option.selected && <Icon.Check size={12} />}
            </span>
          </div>
        ))}
        {create !== null && (
          <div
            id={optionId(shown.length)}
            role="option"
            aria-selected="false"
            className="menu-item prop-picker__option"
            data-active={active === shown.length}
            onPointerMove={() => setAt(shown.length)}
            onClick={() => choose(shown.length)}
          >
            <span className="prop-picker__label">{create}</span>
          </div>
        )}
      </div>
      {props.status === "loading" && <div className="prop-picker__line">Loading…</div>}
      {props.status === "failed" && (
        <div className="prop-picker__line" role="alert">
          The list could not be read.
          <button type="button" className="btn btn--default btn--sm" onClick={props.onRetry}>
            Retry
          </button>
        </div>
      )}
      {props.status === undefined && count === 0 && <div className="prop-picker__line">Nothing matches.</div>}
    </div>,
    document.body,
  );
}
