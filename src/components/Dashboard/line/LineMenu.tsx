/**
 * The menu of the project line (`PRL-project-line.md` PRL-FR-OGVE): the few
 * controls that rule the whole Factory. Each choice is an act of the author,
 * and it goes to the core as one operation.
 */
import { useEffect, useRef, useState, type KeyboardEvent } from "react";

import { Icon } from "../../icons";
import type { FactoryComponent, FactoryLevel } from "../../../types";
import { LEVELS } from "../../Factory/factoryModel";

export interface LineMenuProps {
  /** Null while the Factory state is not read: the entries that need it are off. */
  level: FactoryLevel | null;
  paused: boolean;
  components: readonly FactoryComponent[];
  component: string | null;
  waiting: number;
  onLevel: (level: FactoryLevel) => void;
  onPause: () => void;
  onResume: () => void;
  onSpend: () => void;
  onComponent: (name: string | null) => void;
  onWaits: () => void;
  onOpenMap: () => void;
  onReconcile: () => void;
  /** DRV-FR-DZUI: it starts nothing. */
  onDrift: () => void;
  onSettings?: () => void;
}

export function LineMenu(props: LineMenuProps) {
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const toggle = useRef<HTMLButtonElement>(null);
  const items = () => [...(root.current?.querySelectorAll<HTMLElement>("[data-menu-entry]:not([aria-disabled])") ?? [])];

  useEffect(() => {
    if (!open) return;
    items()[0]?.focus();
    const onDown = (e: PointerEvent) => {
      if (!root.current?.contains(e.target as Node)) setOpen(false);
    };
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
    if (e.key === "Tab") return setOpen(false);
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

  const entry = (label: string, run: (() => void) | undefined, options: { checked?: boolean; off?: boolean } = {}) => {
    const off = options.off || !run;
    return (
      <button
        key={label}
        type="button"
        role={options.checked === undefined ? "menuitem" : "menuitemradio"}
        aria-checked={options.checked}
        aria-disabled={off || undefined}
        tabIndex={-1}
        data-menu-entry=""
        className={off ? "menu-item menu-item--disabled" : "menu-item"}
        onClick={() => {
          if (off) return;
          setOpen(false);
          toggle.current?.focus();
          run?.();
        }}
      >
        {options.checked !== undefined && (
          <span className="dash-menu__check" aria-hidden="true">
            {options.checked && <Icon.Check size={12} />}
          </span>
        )}
        {label}
      </button>
    );
  };

  return (
    <div className="dash-menu" ref={root} onKeyDown={onKeyDown}>
      <button
        ref={toggle}
        type="button"
        className="btn btn--ghost btn--icon-sm"
        aria-label="Project controls"
        title="Project controls"
        aria-haspopup="menu"
        aria-expanded={open}
        data-testid="line-menu"
        onClick={() => setOpen((v) => !v)}
      >
        <Icon.More size={16} />
      </button>
      {open && (
        <div className="menu dash-menu__list" role="menu" aria-label="Project controls">
          <div role="group" aria-label="How work starts">
            <div className="dash-menu__label" aria-hidden="true">
              How work starts
            </div>
            {LEVELS.map(({ level, label }) =>
              entry(label, () => props.onLevel(level), { checked: props.level === level, off: props.level === null }),
            )}
          </div>
          <div className="menu-sep" role="separator" />
          {props.paused
            ? entry("Resume new runs", props.onResume, { off: props.level === null })
            : entry("Pause new runs", props.onPause, { off: props.level === null })}
          {entry("Spend and limit…", props.onSpend)}
          {props.components.length > 0 && (
            <div role="group" aria-label="Show component">
              <div className="menu-sep" role="separator" />
              <div className="dash-menu__label" aria-hidden="true">
                Show component
              </div>
              {entry("Program", () => props.onComponent(null), { checked: props.component === null })}
              {props.components.map((c) =>
                entry(c.name, () => props.onComponent(c.name), { checked: props.component === c.name }),
              )}
            </div>
          )}
          <div className="menu-sep" role="separator" />
          {entry(props.waiting > 0 ? `Waits for you (${props.waiting})` : "Waits for you", props.onWaits)}
          {entry("Open the plan in the Map", props.onOpenMap)}
          {entry("Reconcile", props.onReconcile)}
          {entry("Check for drift", props.onDrift)}
          {props.onSettings && entry("Factory settings…", props.onSettings)}
        </div>
      )}
    </div>
  );
}
