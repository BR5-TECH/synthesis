/**
 * The question of Send back in the pull request bar (`MGD-merge-decision.md`
 * MGD-FR-MWJB, MGD-FR-QHTL). A new run corrects the work with this text, so the
 * form sends nothing while the text is blank, and a refusal keeps the text.
 */
import { useEffect, useId, useRef, useState } from "react";

import { SEND_BACK_LINE } from "./mgdModel";

export interface SendBackFormProps {
  busy: boolean;
  onSend: (instruction: string) => Promise<void>;
  onCancel: () => void;
}

export function SendBackForm({ busy, onSend, onCancel }: SendBackFormProps) {
  const [text, setText] = useState("");
  const id = useId();
  const field = useRef<HTMLTextAreaElement>(null);
  useEffect(() => field.current?.focus(), []);
  const instruction = text.trim();
  return (
    <form
      className="fac-mgd__send-back"
      aria-label="Send back"
      data-testid="mgd-send-back-form"
      onSubmit={(event) => {
        event.preventDefault();
        if (instruction && !busy) void onSend(instruction);
      }}
    >
      <label className="fac-mgd__question" htmlFor={id}>
        What is wrong?
      </label>
      <textarea
        id={id}
        ref={field}
        className="textarea"
        rows={3}
        value={text}
        readOnly={busy}
        aria-describedby={`${id}-line`}
        onChange={(event) => setText(event.target.value)}
      />
      <div className="fac-mgd__confirm">
        <p className="fac-mgd__confirm-line" id={`${id}-line`}>
          {SEND_BACK_LINE}
        </p>
        <button type="button" className="btn btn--ghost btn--sm" disabled={busy} onClick={onCancel}>
          Cancel
        </button>
        <button type="submit" className="btn btn--primary btn--sm" disabled={busy || !instruction}>
          Send back
        </button>
      </div>
    </form>
  );
}
