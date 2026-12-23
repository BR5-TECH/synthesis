import { useEffect, useRef, type ReactNode } from "react";

/** MIV-FR-PMCA: the question before an action that would lose an unsaved description. */
export function DiscardQuestion({ onDiscard, onStay }: { onDiscard: () => void; onStay: () => void }) {
  return (
    <Question
      label="Discard unsaved changes?"
      testId="miv-discard-question"
      confirm="Discard"
      onConfirm={onDiscard}
      onCancel={onStay}
    >
      Discard unsaved changes?
    </Question>
  );
}

/** A question over the canvas. It holds the focus and the keys while it shows, and gives the focus back. */
export function Question({
  label,
  testId,
  confirm,
  onConfirm,
  onCancel,
  children,
}: {
  label: string;
  testId: string;
  /** The word on the control that goes on. */
  confirm: string;
  onConfirm: () => void;
  onCancel: () => void;
  children: ReactNode;
}) {
  const cancel = useRef<HTMLButtonElement>(null);
  const root = useRef<HTMLDivElement>(null);
  /** What had the focus before the question took it. */
  const opener = useRef<HTMLElement | null>(null);
  useEffect(() => {
    opener.current ??= document.activeElement as HTMLElement | null;
    cancel.current?.focus({ preventScroll: true });
    return () => {
      // The answer moved the focus already, or its control is gone.
      if (document.activeElement === document.body && opener.current?.isConnected) opener.current.focus({ preventScroll: true });
    };
  }, []);
  return (
    <div
      ref={root}
      className="flow-dialog"
      role="alertdialog"
      aria-label={label}
      data-testid={testId}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === "Escape") onCancel();
        if (e.key === "Tab") {
          const all = [...(root.current?.querySelectorAll("button") ?? [])];
          const at = all.indexOf(document.activeElement as HTMLButtonElement);
          e.preventDefault();
          all[(at + (e.shiftKey ? all.length - 1 : 1)) % all.length]?.focus();
        }
      }}
    >
      <p>{children}</p>
      <div className="flow-dialog__actions">
        <button ref={cancel} type="button" className="flow-btn" onClick={onCancel}>
          Cancel
        </button>
        <button type="button" className="flow-btn flow-btn--danger-solid" onClick={onConfirm}>
          {confirm}
        </button>
      </div>
    </div>
  );
}
