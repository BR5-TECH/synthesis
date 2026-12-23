/**
 * `MIV-map-issue-view.md`: when the issue view of the board opens and closes.
 * The open view is kept apart from the selection, because a selection made by
 * a reveal or a marker opens no view (MIV-FR-TTZU).
 */
import { useEffect, useRef, useState } from "react";

import { logInfo } from "../../../logging";
import { findItem } from "../../../state/flowDocument";
import type { FlowCanvasState } from "../useFlowCanvas";
import type { IssueViewHost, UnsavedTexts } from "./host";

interface OpenView {
  id: string;
  /** MIV-FR-HOAE: advances at each open that takes the focus. 0 for a view that takes none. */
  focusSignal: number;
}

/** MIV-FR-PMCA: what waits for the answer to `Discard unsaved changes?`. */
interface Leaving {
  /** Go on with the action of the author. */
  go: () => void;
}

export function useIssueView(
  c: FlowCanvasState,
  host: IssueViewHost | undefined,
  /** Whether a click on the item opens its view: not a ghost card (MIV-FR-TTZU). */
  opens: (itemId: string) => boolean,
) {
  const enabled = c.board;
  const blocked = host?.blocked === true;
  const [ownTexts] = useState<UnsavedTexts>(() => new Map());
  const texts = host?.texts ?? ownTexts;
  const [open, setOpen] = useState<OpenView | null>(() =>
    host?.initialOpen ? { id: host.initialOpen, focusSignal: 0 } : null,
  );
  const [leaving, setLeaving] = useState<Leaving | null>(null);
  const only = c.selection.length === 1 ? c.selection[0] : null;
  const exists = open !== null && c.doc !== null && findItem(c.doc, open.id) !== undefined;

  // MIV-FR-HULC: another selection, no selection, or a drag closes the view.
  // MIV-FR-ITSA: so does the review sheet.
  const dragging = c.lifted !== null;
  const closes = open !== null && (only !== open.id || dragging || blocked);
  // MIV-FR-PMCA: unsaved text holds the view until the author answers. The
  // review sheet asks nothing, because the text stays for the next open.
  // Read when it is asked: the editor changes the map and renders no canvas.
  const unsaved = () => open !== null && exists && texts.has(open.id);
  const held = closes && !blocked && unsaved();
  const closing = closes && !held ? open.id : null;
  const cause = blocked ? "review" : dragging ? "drag" : "selection";
  useEffect(() => {
    if (closing === null) return;
    // A click on another item may open its view before this runs: keep it.
    setOpen((prev) => (prev?.id === closing ? null : prev));
    setLeaving(null);
    logInfo(["frontend"], "issue view closed", { cause });
  }, [closing, cause]);
  useEffect(() => {
    if (!held) return;
    setLeaving((prev) => prev ?? { go: () => setOpen(null) });
  }, [held]);

  // MIV-FR-RPAU: the host keeps the open view for the next mount.
  const report = useRef(host?.onOpenChange);
  report.current = host?.onOpenChange;
  const openId = open?.id ?? null;
  useEffect(() => {
    report.current?.(openId);
  }, [openId]);

  /** MIV-FR-PMCA: run `go`, after the question where it would lose unsaved text. */
  const leave = (go: () => void) => {
    if (unsaved()) setLeaving({ go });
    else go();
  };

  const signal = useRef(0);
  const openNow = (id: string, focus: boolean) => {
    c.setSelection([id]);
    c.setSelectedEdge(null);
    c.setEditingName(null);
    if (focus) signal.current += 1;
    setOpen({ id, focusSignal: focus ? signal.current : 0 });
    logInfo(["frontend"], "issue view opened", {});
  };
  /**
   * MIV-FR-SVXH: open the view of an item, selecting it. A step to another
   * item and a revealed thread take no focus (MIV-FR-HIHD, SMP-FR-VCEU).
   * `before` runs first, for example to show the item on the canvas.
   */
  const openFor = (id: string, focus = true, before?: () => boolean): void => {
    if (!enabled || blocked || !opens(id)) return;
    const go = () => {
      if (before && !before()) return;
      openNow(id, focus);
    };
    if (open?.id === id) go();
    else leave(go);
  };

  /** MIV-FR-YPWK: close the view; the item stays selected and takes the focus. */
  const closeNow = () => {
    if (open === null) return;
    const id = open.id;
    setOpen(null);
    logInfo(["frontend"], "issue view closed", { cause: "close" });
    const card = c.surfaceRef.current?.querySelector<HTMLElement>(
      `[data-testid="flow-item-${id.replace(/["\\]/g, "\\$&")}"]`,
    );
    card?.focus({ preventScroll: true });
  };

  /** SMP-FR-VCEU: close the view for a thread that shows elsewhere. The focus and the text stay. */
  const dismiss = () => {
    if (open === null) return;
    setOpen(null);
    logInfo(["frontend"], "issue view closed", { cause: "reveal" });
  };

  const discard = () => {
    const go = leaving?.go;
    if (open) texts.delete(open.id);
    setLeaving(null);
    logInfo(["frontend"], "issue view discards an unsaved description", {});
    go?.();
  };
  /** MIV-FR-PMCA: the text is saved while the question shows, so the action of the author goes on. */
  const settled = () => {
    if (leaving === null) return;
    setLeaving(null);
    leaving.go();
  };
  /** Stay with the text: the item is the selection again. */
  const stay = () => {
    setLeaving(null);
    if (open && only !== open.id) c.setSelection([open.id]);
  };

  const shown = enabled && open !== null && exists && (!closes || held) ? open : null;
  return {
    shown,
    openFor,
    /** MIV-FR-YPWK, with the question of MIV-FR-PMCA. `then` runs after the close. */
    close: (then?: () => void) =>
      leave(() => {
        closeNow();
        then?.();
      }),
    dismiss,
    settled,
    texts,
    /** MIV-FR-PMCA: the question that shows, or null. */
    question: shown !== null && leaving !== null ? { discard, stay } : null,
  };
}

export type IssueViewState = ReturnType<typeof useIssueView>;
