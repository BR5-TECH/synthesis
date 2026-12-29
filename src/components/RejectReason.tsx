/**
 * The reject form (`INB-decision-inbox.md` INB-FR-CUIJ, INB-FR-CEUV,
 * INB-FR-DXLC): why the author rejects something, what the rejection does, and the
 * act. The reason is optional, and one click gives a common one.
 */
import { useId, useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";
import { flushSync } from "react-dom";

import { useDefaultAgentName } from "../state/defaultAgentName";

/** INB-FR-DXLC: the reasons that one click gives. */
export const COMMON_REASONS = ["Already done", "Not needed", "Not now", "Wrong approach"] as const;

/** INB-FR-DXLC: put the words of a common reason before the text, or take them out. */
export function toggleReason(text: string, reason: string): string {
  const words = `${reason}.`;
  if (!text.includes(words)) return `${words} ${text}`;
  return text.replace(words, "").trimStart();
}

export function RejectReason({
  effect,
  act = "Reject",
  working = "Rejecting…",
  busy,
  error = null,
  onReject,
  onCancel,
}: {
  /** What the rejection does, in one sentence. */
  effect: string;
  act?: string;
  working?: string;
  busy: boolean;
  error?: string | null;
  /** The reason with no space around it. It is empty where the author gave none. */
  onReject: (reason: string) => void;
  onCancel: () => void;
}) {
  const agent = useDefaultAgentName();
  const [text, setText] = useState("");
  const field = useRef<HTMLTextAreaElement>(null);
  const form = useRef<HTMLDivElement>(null);
  const cancel = useRef<HTMLButtonElement>(null);
  const id = useId();
  const reject = () => {
    if (!busy) onReject(text.trim());
  };
  useLayoutEffect(() => {
    field.current?.focus();
    // The acts stand below the field, so the whole form comes into view.
    form.current?.scrollIntoView?.({ block: "nearest" });
  }, []);
  const toggle = (reason: string) => {
    // At once, so that no letter that the author types next goes to the button.
    flushSync(() => setText((now) => toggleReason(now, reason)));
    const area = field.current;
    area?.focus();
    area?.setSelectionRange(area.value.length, area.value.length);
  };
  const onKeyDown = (e: KeyboardEvent) => {
    const sends = e.key === "Enter" && (e.metaKey || e.ctrlKey);
    if (e.key !== "Escape" && !sends) return;
    // The key belongs to the form, and not to the surface around it.
    e.preventDefault();
    e.stopPropagation();
    if (sends) reject();
    // As the click of Cancel, so the page around the form gives the focus back.
    else cancel.current?.click();
  };
  return (
    <div ref={form} className="reject-reason" data-testid="reject-form" onKeyDown={onKeyDown}>
      <label className="reject-reason__label" htmlFor={id}>
        Why?
      </label>
      <textarea
        ref={field}
        id={id}
        className="input"
        rows={2}
        placeholder={`Optional. ${agent} learns from your reason and proposes better work.`}
        value={text}
        onChange={(e) => setText(e.target.value)}
      />
      <div className="reject-reason__common" role="group" aria-label="Common reasons">
        {COMMON_REASONS.map((reason) => (
          <button
            key={reason}
            type="button"
            className="reject-reason__chip"
            aria-pressed={text.includes(`${reason}.`)}
            disabled={busy}
            onClick={() => toggle(reason)}
          >
            {reason}
          </button>
        ))}
      </div>
      <p className="reject-reason__effect">{effect}</p>
      {error && (
        <p className="reject-reason__error" role="alert">
          {error}
        </p>
      )}
      <div className="reject-reason__acts">
        <button type="button" className="btn btn--default btn--sm" disabled={busy} onClick={reject}>
          {busy ? working : act}
        </button>
        <button ref={cancel} type="button" className="btn btn--ghost btn--sm" disabled={busy} onClick={onCancel}>
          Cancel
        </button>
      </div>
    </div>
  );
}
