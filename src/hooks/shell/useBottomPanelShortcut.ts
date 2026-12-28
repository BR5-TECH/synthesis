/**
 * SNV-FR-KQWD: ⌘J on macOS and Ctrl+J on other platforms open and close the
 * bottom panel, from every surface of the main window. A terminal with the
 * focus keeps Ctrl+J for its session (TRM-FR-RFVP).
 */
import { useEffect, useRef } from "react";

import { isMacPlatform } from "../../platform";

/**
 * SNV-FR-56: what a mounted floating overlay is, whichever component owns it. The
 * discussion panel, its composer, and an issue of the Map are parts of their tab.
 */
const OVERLAY =
  '[role="dialog"]:not(.action-control__panel, .draft-composer, .miv-sheet), [role="alertdialog"], [role="menu"], .menu, [data-floating-overlay]';

export function useBottomPanelShortcut({
  active,
  visible,
  canOpen,
  onToggle,
}: {
  /** False while the window shows no project. */
  active: boolean;
  visible: boolean;
  /** SNV-FR-48: false while the toggle of the stored surface is disabled. */
  canOpen: boolean;
  onToggle: () => void;
}): void {
  const latest = useRef({ visible, canOpen, onToggle });
  latest.current = { visible, canOpen, onToggle };
  useEffect(() => {
    if (!active) return;
    const onKeyDown = (e: KeyboardEvent) => {
      const mac = isMacPlatform();
      const command = mac ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey;
      if (!command || e.shiftKey || e.altKey || e.key.toLowerCase() !== "j") return;
      e.preventDefault();
      if (e.repeat || document.querySelector(OVERLAY)) return;
      const now = latest.current;
      if (now.visible || now.canOpen) now.onToggle();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [active]);
}
