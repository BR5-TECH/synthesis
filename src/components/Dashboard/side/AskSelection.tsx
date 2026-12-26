/**
 * **Ask** for a selection of text in the side (`DSD-dashboard-side.md`
 * DSD-FR-NELW). A document has its own in the Editor; this one serves a
 * feature, a change request, a run, a merge, and a milestone.
 */
import { useEffect, useRef, useState, type ReactNode } from "react";

export function AskSelection({
  agent,
  onAsk,
  children,
}: {
  agent: string;
  onAsk: (text: string) => void;
  children: ReactNode;
}) {
  const root = useRef<HTMLDivElement>(null);
  const [asked, setAsked] = useState<{ text: string; top: number; left: number } | null>(null);

  useEffect(() => {
    const read = () => {
      const el = root.current;
      const selection = window.getSelection();
      const text = selection?.toString().trim() ?? "";
      if (!el || !selection || selection.rangeCount === 0 || text === "") return setAsked(null);
      const range = selection.getRangeAt(0);
      if (!el.contains(range.commonAncestorContainer)) return setAsked(null);
      const box = el.getBoundingClientRect();
      const at = range.getBoundingClientRect?.() ?? box;
      setAsked({
        text,
        top: Math.max(4, at.top - box.top - 34),
        left: Math.max(4, Math.min(at.left - box.left, box.width - 120)),
      });
    };
    document.addEventListener("selectionchange", read);
    return () => document.removeEventListener("selectionchange", read);
  }, []);

  return (
    <div className="dash-ask" ref={root}>
      {children}
      {asked && (
        <button
          type="button"
          className="btn btn--default btn--sm dash-ask__button"
          style={{ top: asked.top, left: asked.left }}
          // The selection stays while the button takes the press.
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => {
            onAsk(asked.text);
            window.getSelection()?.removeAllRanges();
            setAsked(null);
          }}
        >
          Ask {agent}
        </button>
      )}
    </div>
  );
}
