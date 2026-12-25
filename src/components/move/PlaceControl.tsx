/**
 * Where a local project works, in the status bar
 * (`../../../specifications/ui/STB-status-bar.md` STB-FR-NBXO). A window of an
 * environment has the badge in its place.
 */
import { useEffect, useRef, useState } from "react";

import { Icon } from "../icons";

interface PlaceControlProps {
  onMove: () => void;
  onSettings: () => void;
}

export function PlaceControl({ onMove, onSettings }: PlaceControlProps) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const onDown = (event: MouseEvent) => {
      if (!ref.current?.contains(event.target as Node)) setOpen(false);
    };
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      setOpen(false);
      ref.current?.querySelector("button")?.focus();
    };
    document.addEventListener("mousedown", onDown);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onDown);
      document.removeEventListener("keydown", onKey);
    };
  }, [open]);
  const choose = (act: () => void) => () => {
    setOpen(false);
    // The dialog gives the focus back to this control.
    ref.current?.querySelector("button")?.focus();
    act();
  };
  return (
    <div className="env-badge" ref={ref}>
      <button
        type="button"
        className="env-badge__button"
        aria-haspopup="menu"
        aria-expanded={open}
        title="This project is on this computer"
        onClick={() => setOpen(!open)}
      >
        <Icon.Monitor size={12} />
        <span className="env-badge__name">This computer</span>
      </button>
      {open && (
        <div
          className="env-badge__menu"
          role="menu"
          aria-label="This computer"
          data-floating-overlay=""
        >
          <dl className="env-badge__facts">
            <dt>When it sleeps</dt>
            <dd>Runs wait</dd>
          </dl>
          <button type="button" role="menuitem" onClick={choose(onMove)}>
            Move project…
          </button>
          <button type="button" role="menuitem" onClick={choose(onSettings)}>
            Environment settings
          </button>
        </div>
      )}
    </div>
  );
}
