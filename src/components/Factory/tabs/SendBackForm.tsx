/**
 * The question of Send back in the pull request bar (`MGD-merge-decision.md`
 * MGD-FR-MWJB, MGD-FR-QHTL) and in the action row of a run (GRU-FR-WPZN). A new run corrects the work with this text, so the
 * form sends nothing while the text is blank, and a refusal keeps the text.
 */
import { useEffect, useId, useRef, useState } from "react";

import { SEND_BACK_LINE } from "./mgdModel";

export interface SendBackFormProps {
  busy: boolean;
  /** Answers whether a run started. */
  onSend: (instruction: string) => Promise<boolean>;
  onCancel: () => void;
  /** What happens to the branch and the pull request. */
  line?: string;
  /** The height of the field in lines. */
  rows?: number;
}

export function SendBackForm({
  busy,
  onSend,
  onCancel,
  line = SEND_BACK_LINE,
  rows = 3,
}: SendBackFormProps) {
  const [text, setText] = useState("");
  const id = useId();
  const field = useRef<HTMLTextAreaElement>(null);
  // MGD-FR-QHTL: a refusal gives the focus back to the text.
  const [refused, setRefused] = useState(0);
  useEffect(() => field.current?.focus(), [refused]);
  const instruction = text.trim();
  return (
    <form
      className="fac-mgd__send-back"
      aria-label="Send back"
      data-testid="mgd-send-back-form"
      onSubmit={(event) => {
        event.preventDefault();
        if (!instruction || busy) return;
        void onSend(instruction).then((started) => {
          if (!started) setRefused((n) => n + 1);
        });
      }}
    >
      <label className="fac-mgd__question" htmlFor={id}>
        What is wrong?
      </label>
      <textarea
        id={id}
        ref={field}
        className="textarea"
        rows={rows}
        value={text}
        readOnly={busy}
        aria-describedby={`${id}-line`}
        onChange={(event) => setText(event.target.value)}
      />
      <div className="fac-mgd__confirm">
        <p className="fac-mgd__confirm-line" id={`${id}-line`}>
          {line}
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
