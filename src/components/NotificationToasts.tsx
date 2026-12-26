import { useEffect, useRef, useState, type MouseEvent } from "react";
import { Icon } from "./icons";
import { ToastActionMenu } from "./ToastActionMenu";
import {
  dismissToast,
  INFO_TOAST_MS,
  useToasts,
  type NotificationLevel,
  type ToastEntry,
} from "../state/toasts";

/**
 * NTF-FR-LAWP: the height of the status bar (STB-FR-01), as its stylesheet
 * gives it, so the stack stands immediately above it.
 */
export const STATUS_BAR_HEIGHT = "calc(var(--font-ui-size) * 26 / 13)";

const LEVEL_ICON = {
  Info: Icon.Info,
  Warn: Icon.Warning,
  Error: Icon.ErrorCircle,
} as const satisfies Record<NotificationLevel, unknown>;

/**
 * One toast (`NTF-notifications.md` NTF-FR-DGLS through NTF-FR-OPCD).
 *
 * The click target and the dismissal are two buttons, so each is in the tab
 * order and operable with the keyboard. Nothing here takes focus when the toast
 * appears (NTF-FR-BVCG).
 */
function ToastItem({
  toast,
  onActivate,
}: {
  toast: ToastEntry;
  onActivate: (address: string, key: string) => void;
}) {
  const [hovered, setHovered] = useState(false);
  const [focusedWithin, setFocusedWithin] = useState(false);
  const paused = hovered || focusedWithin;

  // NTF-FR-YJAE: the time an Info toast has left. A pause keeps what remained;
  // a replacement (a new revision) starts the full time again.
  const remaining = useRef(INFO_TOAST_MS);
  const revision = useRef(toast.revision);

  useEffect(() => {
    if (revision.current !== toast.revision) {
      revision.current = toast.revision;
      remaining.current = INFO_TOAST_MS;
    }
    if (toast.level !== "Info" || toast.rows?.length || paused) return;
    const startedAt = Date.now();
    const timer = window.setTimeout(
      () => dismissToast(toast.key),
      remaining.current,
    );
    return () => {
      window.clearTimeout(timer);
      remaining.current = Math.max(0, remaining.current - (Date.now() - startedAt));
    };
  }, [toast.key, toast.level, toast.rows?.length, toast.revision, paused]);

  const LevelIcon = LEVEL_ICON[toast.level];

  const rootRef = useRef<HTMLDivElement>(null);

  // The activation runs first. An unreachable address then shows its toast in
  // the slot this click frees (NTF-FR-20).
  const onClick = (e: MouseEvent<HTMLButtonElement>) => {
    // SNV-FR-TLXS: a press that ends a text selection in the toast is a copy
    // gesture, so the toast stays and does not act.
    const selection = window.getSelection();
    if (
      selection !== null &&
      !selection.isCollapsed &&
      selection.toString() !== "" &&
      selection.anchorNode !== null &&
      e.currentTarget.contains(selection.anchorNode)
    )
      return;
    if (toast.address) onActivate(toast.address, toast.key);
    dismissToast(toast.key);
  };

  // NTF-FR-BVCG: a keyboard author who dismisses a toast keeps a place to
  // work from. Focus moves to a neighbouring toast when one exists.
  const onDismissClick = () => {
    const root = rootRef.current;
    if (root?.contains(document.activeElement)) {
      const neighbour = root.nextElementSibling ?? root.previousElementSibling;
      neighbour?.querySelector<HTMLElement>("button")?.focus();
    }
    dismissToast(toast.key);
  };

  return (
    <div
      // NTF-FR-OPCD: Info is polite, Warn and Error are assertive.
      ref={rootRef}
      role={toast.level === "Info" ? "status" : "alert"}
      className="ntf-toast card"
      data-testid="notification-toast"
      data-level={toast.level}
      data-key={toast.key}
      onPointerEnter={() => setHovered(true)}
      onPointerLeave={() => setHovered(false)}
      onFocus={() => setFocusedWithin(true)}
      onBlur={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget as Node | null)) {
          setFocusedWithin(false);
        }
      }}
      style={{
        pointerEvents: "auto",
        display: "flex",
        alignItems: "flex-start",
        gap: 8,
        padding: "10px 12px",
        boxShadow: "var(--shadow-3)",
        // Opaque over whatever it covers, so no two sets of text read through
        // one another.
        background: "var(--bg-elevated, var(--bg-panel))",
      }}
    >
      <div style={{ flex: 1, minWidth: 0, display: "flex", flexDirection: "column", gap: 4 }}>
        <button
          type="button"
          className="ntf-toast__target"
          data-testid="notification-toast-target"
          onClick={onClick}
          style={{
            minWidth: 0,
            display: "flex",
            flexDirection: "column",
            gap: 2,
            padding: 0,
            border: 0,
            background: "none",
            color: "inherit",
            font: "inherit",
            textAlign: "start",
            cursor: "pointer",
          }}
        >
          <span
            style={{
              display: "flex",
              alignItems: "center",
              gap: 6,
              fontSize: "var(--fs-ui-xs)",
              fontWeight: 600,
              color: "var(--fg-2)",
            }}
          >
            <LevelIcon size={12} className="icon" />
            <span data-testid="notification-toast-level">{toast.level}</span>
            {toast.projectName ? (
              <span
                data-testid="notification-toast-project"
                style={{ fontWeight: 400, overflowWrap: "anywhere" }}
              >
                {toast.projectName}
              </span>
            ) : null}
          </span>
          {/* SNV-FR-TLXS: the title and body are reading content. */}
          <span
            className="ntf-toast__text"
            style={{
              fontSize: "var(--fs-ui-sm)",
              fontWeight: 600,
              lineHeight: 1.4,
              overflowWrap: "anywhere",
            }}
          >
            {toast.title}
          </span>
          {toast.body !== "" && (
            <span
              className="ntf-toast__text"
              style={{
                fontSize: "var(--fs-ui-sm)",
                lineHeight: 1.45,
                overflowWrap: "anywhere",
              }}
            >
              {toast.body}
            </span>
          )}
        </button>
        {/* NTF-FR-EEWF: a row is a thing to do, and its toast stays. */}
        {!toast.address && toast.rows && toast.rows.length > 0 && (
          <ul className="ntf-toast__rows">
            {toast.rows.map((row) => (
              <li key={row.text}>
                <span className="ntf-toast__text">{row.text}</span>
                <button type="button" className="btn btn--default btn--sm" onClick={row.onActivate}>
                  {row.button}
                </button>
              </li>
            ))}
          </ul>
        )}
        {/* NTF-FR-XNCG: the link is a control of its own after the body. It
            runs the surface's action and leaves the toast in the stack. */}
        {!toast.address && toast.link && (
          <button
            type="button"
            className="btn btn--ghost btn--sm"
            data-testid="notification-toast-link"
            style={{ alignSelf: "flex-start" }}
            onClick={() => toast.link?.onActivate()}
          >
            {toast.link.label}
          </button>
        )}
        {/* NTF-FR-JXQL: the action menu of a toast with an address. A
            succeeded pick removes the toast (NTF-FR-LHVU). */}
        {toast.address && toast.menu && (
          <ToastActionMenu menu={toast.menu} onDone={() => dismissToast(toast.key)} />
        )}
      </div>
      <button
        type="button"
        className="icon-btn"
        // NTF-FR-RPZS: "Acknowledge" on the model downgrade toast.
        aria-label={toast.dismissLabel ?? "Dismiss"}
        onClick={onDismissClick}
        style={{ flex: "0 0 auto" }}
      >
        <Icon.X size={12} className="icon" />
      </button>
    </div>
  );
}

/**
 * The toast stack of the notification facility (`NTF-notifications.md`
 * NTF-FR-HZNF, NTF-FR-LAWP, NTF-FR-BVCG).
 *
 * Anchored at the bottom-trailing corner of the shell, immediately above the
 * status bar (STB-FR-01), so it covers no tab header, no control of the tab
 * strip, no band above an Editor's editing surface (EFR-FR-AVML), no action
 * control of a tab (ACT-FR-01), and no control of the status bar. The newest
 * toast is nearest the corner (NTF-FR-HZNF).
 *
 * It is **not** one of the main window's mutually-exclusive floating overlays
 * (SNV-FR-56): it takes no focus and may show while a modal or a dropdown is
 * open. `pointerEvents` is `none` on the region and `auto` on each toast, which
 * makes "intercepts no pointer event outside the toasts" a property of the
 * layout rather than a promise. `fixed` resolves against the viewport, which is
 * what "above the status bar" means at the App root.
 */
export function NotificationToasts({
  onActivate,
}: {
  onActivate: (address: string, key: string) => void;
}) {
  const toasts = useToasts();
  if (toasts.length === 0) return null;
  return (
    <div
      data-testid="notification-toast-stack"
      style={{
        position: "fixed",
        bottom: `calc(${STATUS_BAR_HEIGHT} + 8px)`,
        right: 12,
        zIndex: 250,
        pointerEvents: "none",
        width: 360,
        maxWidth: "40vw",
        display: "flex",
        // NTF-FR-HZNF: the newest toast comes first, nearest the corner.
        flexDirection: "column-reverse",
        gap: 8,
      }}
    >
      {toasts.map((toast) => (
        <ToastItem key={toast.key} toast={toast} onActivate={onActivate} />
      ))}
    </div>
  );
}
