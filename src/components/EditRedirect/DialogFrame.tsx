/**
 * The frame that both forms of the dialog "Where does this edit go?" share
 * (`EDR-edit-redirect.md` EDR-FR-BNWF, EDR-FR-AGJX): modal, with the focus on its
 * first choice and inside itself, and back at the opener when it closes.
 */
import { useEffect, useRef, useState, type ReactNode, type RefObject } from "react";

import { useModalFocus } from "../../hooks/useModalFocus";

export function DialogFrame({
  text,
  children,
  error,
  busy,
  primary,
  canContinue,
  initialFocus,
  opener: asked = null,
  onCancel,
  onSubmit,
  testId,
}: {
  /** The one sentence under the title. */
  text: ReactNode;
  children: ReactNode;
  /** The refusal in words. */
  error: string | null;
  busy: boolean;
  primary: string;
  canContinue: boolean;
  initialFocus: RefObject<HTMLElement | null>;
  /** The control that asked for the dialog, else the one with the focus now. */
  opener?: HTMLElement | null;
  onCancel: () => void;
  onSubmit: () => void;
  testId: string;
}) {
  const surfaceRef = useRef<HTMLDivElement>(null);
  const [opener] = useState(() => asked ?? (document.activeElement as HTMLElement | null));
  // A control that is disabled while the choice is sent loses the focus, so it gets
  // the focus back after a refusal.
  const last = useRef<HTMLElement | null>(null);
  useEffect(() => {
    if (!busy && last.current?.isConnected && !surfaceRef.current?.contains(document.activeElement)) last.current.focus();
  }, [busy]);
  const cancel = () => {
    if (!busy) onCancel();
  };
  useModalFocus(surfaceRef, cancel, {
    returnFocus: opener,
    initialFocus: () => initialFocus.current,
    capture: true,
  });
  return (
    <div
      className="scrim"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) cancel();
      }}
    >
      <div
        ref={surfaceRef}
        className="modal edit-redirect"
        onFocus={(e) => void (last.current = e.target)}
        role="dialog"
        aria-modal="true"
        aria-labelledby="edit-redirect-title"
        aria-describedby="edit-redirect-text"
        data-testid={testId}
      >
        <div className="modal__head">
          <h2 className="modal__title" id="edit-redirect-title">
            Where does this edit go?
          </h2>
        </div>
        <div className="modal__body">
          <p className="edit-redirect__text" id="edit-redirect-text">
            {text}
          </p>
          <fieldset className="edit-redirect__choices" disabled={busy}>
            <legend className="sr-only">Where the edit goes</legend>
            {children}
          </fieldset>
          {error && (
            <p className="edit-redirect__error" id="edit-redirect-error" role="alert">
              {error}
            </p>
          )}
        </div>
        <div className="modal__actions">
          <button type="button" className="btn btn--ghost" disabled={busy} onClick={cancel}>
            Cancel
          </button>
          <button
            type="button"
            className="btn btn--primary"
            disabled={!canContinue}
            onClick={onSubmit}
            data-testid="edit-redirect-continue"
          >
            {primary}
          </button>
        </div>
      </div>
    </div>
  );
}

/** EDR-FR-TOHN: the field of the name of a new stream. */
export function StreamName({
  value,
  invalid,
  onChange,
  onEnter,
}: {
  value: string;
  invalid: boolean;
  onChange: (value: string) => void;
  onEnter: (e: React.KeyboardEvent) => void;
}) {
  const field = useRef<HTMLLabelElement>(null);
  // The field opens under its row, which can be the last one of a list that scrolls.
  useEffect(() => {
    // In a block: Chromium answers a promise, which is no clean-up of an effect.
    field.current?.scrollIntoView?.({ block: "nearest" });
  }, []);
  return (
    <label ref={field} className="picker-field edit-redirect__panel">
      <span className="picker-field__label">Stream name</span>
      <input
        className="input"
        value={value}
        onChange={(e) => onChange(e.target.value)}
        onKeyDown={onEnter}
        aria-invalid={invalid}
        aria-describedby={invalid ? "edit-redirect-error" : undefined}
      />
    </label>
  );
}
