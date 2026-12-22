/**
 * The copy control of one agent note
 * (`../../../specifications/ui/GRU-graduation-runs.md` GRU-FR-HZES).
 *
 * It writes the text of the note, and nothing else, to the system clipboard.
 * The row renders a failure, so the control only reports how the write ended.
 */

import { useEffect, useRef, useState } from "react";

import { logInfo, logWarn } from "../../logging";
import type { AgentNote } from "../../types";
import { Icon } from "../icons";

/** GRU-FR-HZES: how long the check mark shows after a copy. */
const COPIED_MS = 2000;

export function CopyNoteButton({
  runId,
  note,
  onResult,
}: {
  runId: string;
  note: AgentNote;
  /** The write ended: true when the text is on the clipboard. */
  onResult: (copied: boolean) => void;
}) {
  // The number of the last copy while its check mark shows, or 0. A new copy
  // is a new number, so its two seconds start again.
  const [copied, setCopied] = useState(0);
  const copies = useRef(0);
  const live = useRef(true);
  useEffect(() => {
    live.current = true;
    return () => {
      live.current = false;
    };
  }, []);
  useEffect(() => {
    if (copied === 0) return;
    const timer = setTimeout(() => setCopied(0), COPIED_MS);
    return () => clearTimeout(timer);
  }, [copied]);

  const failed = (reason: string) => {
    // RNF-FR-ZODV: the ids alone, and never the text of the note.
    logWarn(["frontend"], "agent note could not be copied", { runId, noteId: note.id, reason });
    if (!live.current) return;
    setCopied(0);
    onResult(false);
  };

  const copy = async () => {
    const clipboard = navigator.clipboard;
    if (!clipboard?.writeText) return failed("unavailable");
    try {
      await clipboard.writeText(note.text);
    } catch (e) {
      return failed(e instanceof Error || e instanceof DOMException ? e.name : typeof e);
    }
    logInfo(["frontend"], "agent note copied", { runId, noteId: note.id });
    if (!live.current) return;
    copies.current += 1;
    setCopied(copies.current);
    onResult(true);
  };

  return (
    <>
      <button
        type="button"
        className="btn btn--icon-sm btn--ghost"
        title="Copy note"
        aria-label="Copy note"
        data-copied={copied > 0 || undefined}
        onClick={() => void copy()}
      >
        {copied > 0 ? <Icon.Check size={12} /> : <Icon.Copy size={12} />}
      </button>
      <span className="sr-only" role="status">
        {copied > 0 ? "Copied" : ""}
      </span>
    </>
  );
}
