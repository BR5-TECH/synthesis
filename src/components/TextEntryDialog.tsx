/**
 * The application's own one-field text dialog (`GHA-github-authentication.md`
 * GHA-FR-12, `GLS-global-settings.md` GLS-FR-FAEZ).
 *
 * It takes the place of the browser's own prompt, which the macOS webview does
 * not show: there `window.prompt` returns nothing at once, so an action built
 * on it does nothing at all.
 *
 * It follows the modal rules of `useModalFocus` through `FocusTrapDialog`:
 * focus moves into the field, Tab and Shift+Tab stay inside, Escape and Cancel
 * close it, and focus goes back to the opener. The confirm action is disabled
 * while the trimmed field is empty, while it equals `unchangedFrom`, and while
 * the request runs. A refusal shows in the dialog, which stays open with the
 * typed text; the caller unmounts the dialog on success.
 */
import { useId, useState } from "react";

import { isImeComposing } from "../imeComposition";
import { FocusTrapDialog } from "./FocusTrapDialog";
import { Icon } from "./icons";

interface TextEntryDialogProps {
  title: string;
  /** The label of the one field. */
  label: string;
  /** The words of the confirm action. */
  confirmLabel: string;
  /** What the field holds when the dialog opens. */
  initialValue?: string;
  placeholder?: string;
  /** A value that is no change, so the confirm action stays disabled on it. */
  unchangedFrom?: string;
  /** A field for a path or a URL takes no spelling help and a fixed-width face. */
  mono?: boolean;
  testId?: string;
  onCancel: () => void;
  /**
   * Gets the trimmed value. A rejection carries the sentence to show in the
   * dialog: the caller turns the backend's refusal into words (and logs it).
   */
  onSubmit: (value: string) => Promise<void>;
}

export function TextEntryDialog({
  title,
  label,
  confirmLabel,
  initialValue = "",
  placeholder,
  unchangedFrom,
  mono = false,
  testId,
  onCancel,
  onSubmit,
}: TextEntryDialogProps) {
  const [value, setValue] = useState(initialValue);
  const [error, setError] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const fieldId = useId();
  const titleId = useId();

  const trimmed = value.trim();
  const canSubmit = trimmed !== "" && trimmed !== unchangedFrom && !submitting;

  const submit = async () => {
    if (!canSubmit) return;
    setSubmitting(true);
    setError("");
    try {
      await onSubmit(trimmed);
    } catch (e) {
      setError(typeof e === "string" ? e : e instanceof Error ? e.message : "That failed.");
      setSubmitting(false);
    }
  };

  return (
    <div
      className="scrim"
      onClick={(e) => {
        if (e.target === e.currentTarget && !submitting) onCancel();
      }}
    >
      <FocusTrapDialog
        className="modal"
        aria-labelledby={titleId}
        data-testid={testId}
        onClose={submitting ? null : onCancel}
        initialFocus={() => document.getElementById(fieldId)}
      >
        <div className="modal__head">
          <div className="modal__title" id={titleId}>
            {title}
          </div>
          <button
            className="btn btn--ghost btn--icon btn--sm"
            aria-label="Close"
            disabled={submitting}
            onClick={onCancel}
          >
            <Icon.X size={12} />
          </button>
        </div>
        {/* No <form>: the body and the actions stay direct children of the
            modal, which is what its layout lays out. Enter in the field submits. */}
        <div className="modal__body">
          <div className="picker-field">
            <label className="picker-field__label" htmlFor={fieldId}>
              {label}
            </label>
            <input
              id={fieldId}
              className={mono ? "input input--mono" : "input"}
              autoComplete="off"
              autoCapitalize="off"
              spellCheck={!mono}
              placeholder={placeholder}
              value={value}
              onChange={(e) => setValue(e.target.value)}
              onKeyDown={(e) => {
                if (e.key !== "Enter" || isImeComposing(e)) return;
                e.preventDefault();
                void submit();
              }}
            />
          </div>
          {error && (
            <span className="picker-error" role="alert">
              ✗ {error}
            </span>
          )}
        </div>
        <div className="modal__actions">
          <button type="button" className="btn btn--ghost" disabled={submitting} onClick={onCancel}>
            Cancel
          </button>
          <button
            type="button"
            className="btn btn--primary"
            disabled={!canSubmit}
            onClick={() => void submit()}
          >
            {confirmLabel}
          </button>
        </div>
      </FocusTrapDialog>
    </div>
  );
}
