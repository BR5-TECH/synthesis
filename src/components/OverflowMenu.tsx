/**
 * An overflow menu: an icon control that opens a short list of actions below
 * it. It is a transient surface of the tab (ACT-FR-12). The band of the
 * Delivery lens and the header of the issue view use it.
 */
import { useEffect, useRef, useState, type KeyboardEvent } from "react";

import { Icon } from "./icons";

export interface OverflowMenuEntry {
  label: string;
  onSelect: () => void;
  /** The entry takes the danger tone, below a separator. */
  danger?: boolean;
}

export function OverflowMenu({
  label,
  entries,
  toggleClassName = "",
}: {
  /** The tooltip and the accessible name of the control and of the menu. */
  label: string;
  entries: readonly OverflowMenuEntry[];
  toggleClassName?: string;
}) {
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const toggle = useRef<HTMLButtonElement>(null);
  const items = () => [...(root.current?.querySelectorAll<HTMLElement>('[role="menuitem"]') ?? [])];
  useEffect(() => {
    if (!open) return;
    items()[0]?.focus();
    const onDown = (e: PointerEvent) => {
      if (!root.current?.contains(e.target as Node)) setOpen(false);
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
    const list = items();
    const at = list.indexOf(document.activeElement as HTMLElement);
    const next =
      e.key === "ArrowDown"
        ? (at + 1) % list.length
        : e.key === "ArrowUp"
          ? (at - 1 + list.length) % list.length
          : e.key === "Home"
            ? 0
            : e.key === "End"
              ? list.length - 1
              : null;
    if (next === null) return;
    e.preventDefault();
    list[next]?.focus();
  };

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
      {open && (
        <div className="menu dlens-menu__list" role="menu" aria-label={label}>
          {entries.map((entry) => (
            <div key={entry.label} role="none">
              {entry.danger && <div className="menu-sep" role="separator" />}
              <button
                type="button"
                role="menuitem"
                className={entry.danger ? "menu-item menu-item--danger" : "menu-item"}
                onClick={() => {
                  setOpen(false);
                  // The entry goes away: a dialog it opens gives the focus back here.
                  toggle.current?.focus();
                  entry.onSelect();
                }}
              >
                {entry.label}
              </button>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
