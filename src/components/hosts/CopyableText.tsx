/** A text that the author uses in another program, with a copy button. */
import { useState } from "react";

export function CopyableText({ text }: { text: string }) {
  const [said, setSaid] = useState("");
  const copy = () =>
    void Promise.resolve()
      .then(() => navigator.clipboard.writeText(text))
      .then(() => setSaid("Copied."))
      .catch(() => setSaid("The text was not copied. Select it and copy it."));
  return (
    <div className="copy-text">
      <pre className="copy-text__text">{text}</pre>
      <div className="env-actions">
        <button type="button" className="btn btn--default btn--sm" onClick={copy}>
          Copy
        </button>
        <span className="env-note" role="status">
          {said}
        </span>
      </div>
    </div>
  );
}
