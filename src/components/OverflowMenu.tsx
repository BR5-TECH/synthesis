/**
 * An overflow menu: an icon control that opens a short list of actions below
 * it. It is a transient surface of the tab (ACT-FR-12). The band of the
 * Delivery lens and the header of the issue view use it.
 */
import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";
import { createPortal } from "react-dom";

import { menuPlacement, type MenuPlacement } from "./FilterableSelect";
import { Icon } from "./icons";

export interface OverflowMenuEntry {
  label: string;
  onSelect: () => void;
  /** The entry takes the danger tone, below a separator. */
  danger?: boolean;
  /** Why the entry is disabled. It shows as its tooltip. */
  disabled?: string;
  /** The entry is the current choice of its group. */
  checked?: boolean;
}

const MENU_WIDTH = 180;

export function OverflowMenu({
  label,
  entries,
  toggleClassName = "",
  floating = false,
}: {
  /** The tooltip and the accessible name of the control and of the menu. */
  label: string;
  entries: readonly OverflowMenuEntry[];
  toggleClassName?: string;
  /** The list shows above everything, for a control in a surface that clips or scales. */
  floating?: boolean;
}) {
  const list = useRef<HTMLDivElement>(null);
  const [place, setPlace] = useState<MenuPlacement | null>(null);
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const toggle = useRef<HTMLButtonElement>(null);
  const items = () => [...(list.current?.querySelectorAll<HTMLElement>('[role="menuitem"]') ?? [])];
  useLayoutEffect(() => {
    if (!open || !floating) return;
    const at = toggle.current?.getBoundingClientRect();
    if (!at || !list.current) return;
    setPlace(
      menuPlacement(at, { width: window.innerWidth, height: window.innerHeight }, list.current.scrollHeight + 2, MENU_WIDTH),
    );
  }, [open, floating]);
  useEffect(() => {
    if (!open) return;
    items()[0]?.focus();
    const onDown = (e: PointerEvent) => {
      const target = e.target as Node;
      if (!root.current?.contains(target) && !list.current?.contains(target)) setOpen(false);
    };
    // The capture phase: a surface that keeps its presses to itself still closes the menu.
    window.addEventListener("pointerdown", onDown, true);
    return () => window.removeEventListener("pointerdown", onDown, true);
  }, [open]);

  const onKeyDown = (e: KeyboardEvent) => {
    if (!open) return;
    if (e.key === "Escape") {
      e.stopPropagation();
      setOpen(false);
      toggle.current?.focus();
      return;
    }
    if (e.key === "Tab") {
      setOpen(false);
      return;
    }
    const all = items();
    const at = all.indexOf(document.activeElement as HTMLElement);
    const next =
      e.key === "ArrowDown"
        ? (at + 1) % all.length
        : e.key === "ArrowUp"
          ? (at - 1 + all.length) % all.length
          : e.key === "Home"
            ? 0
            : e.key === "End"
              ? all.length - 1
              : null;
    if (next === null) return;
    e.preventDefault();
    all[next]?.focus();
  };

  const menu = (
        <div
      ref={list}
      className={floating ? "menu dlens-menu__list dlens-menu__list--floating" : "menu dlens-menu__list"}
      role="menu"
      aria-label={label}
      {...(floating
        ? {
            // The canvas reads a press in here as a press on its chrome.
            "data-flow-chrome": "",
            onPointerDown: (e) => e.stopPropagation(),
            onPointerUp: (e) => e.stopPropagation(),
            style: place
              ? { left: place.left, minWidth: MENU_WIDTH, ...(place.above ? { bottom: place.edge } : { top: place.edge }) }
              // Not `visibility`: a hidden field cannot take the focus.
            : { opacity: 0 },
          }
        : {})}
    >
          {entries.map((entry) => (
            <div key={entry.label} role="none">
              {entry.danger && <div className="menu-sep" role="separator" />}
              <button
                type="button"
                role="menuitem"
                className={["menu-item", entry.danger && "menu-item--danger", entry.disabled && "menu-item--disabled"].filter(Boolean).join(" ")}
                aria-disabled={entry.disabled ? "true" : undefined}
                aria-current={entry.checked ? "true" : undefined}
                title={entry.disabled}
                onClick={() => {
                  if (entry.disabled) return;
                  setOpen(false);
                  // The entry goes away: a dialog it opens gives the focus back here.
                  toggle.current?.focus();
                  entry.onSelect();
                }}
              >
                {entry.checked ? `✓ ${entry.label}` : entry.label}
              </button>
            </div>
          ))}
        </div>
  );

  return (
    <div ref={root} className="dlens-menu" onKeyDown={onKeyDown}>
      <button
        ref={toggle}
        type="button"
        className={`btn btn--ghost btn--sm btn--icon dlens-menu__toggle ${toggleClassName}`.trim()}
        aria-label={label}
        title={label}
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={() => setOpen((o) => !o)}
      >
        <Icon.More size={14} />
      </button>
      {open && (floating ? createPortal(menu, document.body) : menu)}
    </div>
  );
}
