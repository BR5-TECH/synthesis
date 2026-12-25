/**
 * A context menu at a point of the window: a short list of actions. Escape, a
 * press outside it, and an action close it. It gives the focus back to the
 * element that had it.
 */
import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";
import { createPortal } from "react-dom";

import type { OverflowMenuEntry } from "./OverflowMenu";

export function PointMenu({
  label,
  at,
  entries,
  opener,
  onClose,
}: {
  label: string;
  at: { x: number; y: number };
  entries: readonly OverflowMenuEntry[];
  /** The element that takes the focus back. WebKit gives a pressed button no focus, so its owner names it. */
  opener?: HTMLElement | null;
  onClose: () => void;
}) {
  const list = useRef<HTMLDivElement>(null);
  const back = useRef<HTMLElement | null>(null);
  const close = useRef(onClose);
  close.current = onClose;
  const [place, setPlace] = useState({ left: at.x, top: at.y });

  useLayoutEffect(() => {
    const box = list.current?.getBoundingClientRect();
    if (!box) return;
    const inside = (from: number, size: number, limit: number) => Math.max(4, Math.min(from, limit - size - 4));
    setPlace({
      left: inside(at.x, box.width, window.innerWidth),
      top: inside(at.y, box.height, window.innerHeight),
    });
  }, [at.x, at.y]);

  useEffect(() => {
    back.current = opener ?? (document.activeElement instanceof HTMLElement ? document.activeElement : null);
    list.current?.querySelector<HTMLElement>("button")?.focus();
    const onDown = (e: PointerEvent) => {
      if (!list.current?.contains(e.target as Node)) close.current();
    };
    window.addEventListener("pointerdown", onDown, true);
    window.addEventListener("blur", close.current);
    const blur = close.current;
    return () => {
      window.removeEventListener("pointerdown", onDown, true);
      window.removeEventListener("blur", blur);
    };
    // The menu opens one time for each opener.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "Escape" || e.key === "Tab") {
      e.preventDefault();
      e.stopPropagation();
      onClose();
      back.current?.focus();
      return;
    }
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    e.preventDefault();
    const all = [...(list.current?.querySelectorAll<HTMLElement>("button") ?? [])];
    const step = e.key === "ArrowDown" ? 1 : -1;
    all[(all.indexOf(document.activeElement as HTMLElement) + step + all.length) % all.length]?.focus();
  };

  return createPortal(
    <div
      ref={list}
      className="menu dlens-menu__list dlens-menu__list--floating"
      role="menu"
      aria-label={label}
      style={{ left: place.left, top: place.top }}
      onKeyDown={onKeyDown}
    >
      {entries.map((entry) => (
        <button
          key={entry.label}
          type="button"
          role="menuitem"
          className={entry.disabled ? "menu-item menu-item--disabled" : "menu-item"}
          aria-disabled={entry.disabled ? "true" : undefined}
          title={entry.disabled}
          onClick={() => {
            if (entry.disabled) return;
            onClose();
            back.current?.focus();
            entry.onSelect();
          }}
        >
          {entry.label}
        </button>
      ))}
    </div>,
    document.body,
  );
}
