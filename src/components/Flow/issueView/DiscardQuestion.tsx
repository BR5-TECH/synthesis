import { useEffect, useRef } from "react";

/** MIV-FR-PMCA: the question before an action that would lose an unsaved description. */
export function DiscardQuestion({ onDiscard, onStay }: { onDiscard: () => void; onStay: () => void }) {
  const cancel = useRef<HTMLButtonElement>(null);
  const root = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const opener = document.activeElement as HTMLElement | null;
    cancel.current?.focus({ preventScroll: true });
    return () => {
      // The answer moved the focus already, or its control is gone.
      if (document.activeElement === document.body && opener?.isConnected) opener.focus({ preventScroll: true });
    };
  }, []);
  return (
    <div
      ref={root}
      className="flow-dialog"
      role="alertdialog"
      aria-label="Discard unsaved changes?"
      data-testid="miv-discard-question"
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === "Escape") onStay();
        if (e.key === "Tab") {
          const all = [...(root.current?.querySelectorAll("button") ?? [])];
          const at = all.indexOf(document.activeElement as HTMLButtonElement);
          e.preventDefault();
          all[(at + (e.shiftKey ? all.length - 1 : 1)) % all.length]?.focus();
        }
      }}
    >
      <p>Discard unsaved changes?</p>
      <div className="flow-dialog__actions">
        <button ref={cancel} type="button" className="flow-btn" onClick={onStay}>
          Cancel
        </button>
        <button type="button" className="flow-btn flow-btn--danger-solid" onClick={onDiscard}>
          Discard
        </button>
      </div>
    </div>
  );
}
