/**
 * EDT-FR-17 / ESH-FR-SSDV: the source surface itself — the whole file as one
 * editable document, and the sole target of every event on this surface
 * (ESH-FR-VNPW). What is drawn behind it decorates; this is what is edited.
 */
import { indentUnit } from "../../state/indentation";
import { holdEdit } from "../../state/mainBranchWrite";
import type { EditorViewProps } from "./EditorView";

type SourceTextareaProps = Pick<
  EditorViewProps,
  | "session"
  | "doc"
  | "isMarkdown"
  | "blocked"
  | "rememberScroll"
  | "applySourceText"
  | "noteEdit"
  | "sourceText"
  | "sourceAnchors"
  | "captureSourceSelection"
  | "setFocusedThread"
  | "onHostActivate"
> &
  Pick<EditorViewProps["findGroup"], "sourceRef" | "sourceHlRef"> &
  Pick<EditorViewProps["surfaceGroup"], "takeSourceImage"> &
  Pick<EditorViewProps["railGroup"], "showColumn"> & {
    reader: boolean;
    /** EDT-FR-UPNU: a change of the author can write a main branch. */
    guarded: boolean;
  };

export function SourceTextarea({
  session,
  doc,
  isMarkdown,
  blocked,
  rememberScroll,
  applySourceText,
  noteEdit,
  sourceText,
  sourceAnchors,
  captureSourceSelection,
  setFocusedThread,
  onHostActivate,
  sourceRef,
  sourceHlRef,
  takeSourceImage,
  showColumn,
  reader,
  guarded,
}: SourceTextareaProps) {
  // CMT-FR-02 / ESH-FR-SSDV: a source file marks its fragments on its source.
  const railOnSource = !isMarkdown;
  return (
    <textarea
      ref={sourceRef}
      className="editor__source"
      // EZM-FR-OXBL: the reading position stays when the zoom changes.
      data-zoom-scroller=""
      /* ESH-FR-SSDV: what the surface is called follows the shape of the file on
         it — a Markdown file's source is Markdown, and a source file's is
         whatever language it is written in. */
      aria-label={isMarkdown ? "Markdown source" : "Source"}
      value={sourceText}
      spellCheck={false}
      // DTV-FR-THTI: a read-only surface can still be selected and copied. Only
      // a file the tab cannot show takes no selection at all.
      disabled={doc.conflict || doc.unreadable}
      readOnly={blocked}
      // Keep the highlight layer registered with the text it sits behind.
      onScroll={(e) => {
        const hl = sourceHlRef.current;
        // EDT-FR-UERT: the tab keeps the offset for its next activation.
        rememberScroll();
        if (!hl) return;
        hl.scrollTop = e.currentTarget.scrollTop;
        hl.scrollLeft = e.currentTarget.scrollLeft;
      }}
      onMouseUp={captureSourceSelection}
      onKeyUp={captureSourceSelection}
      onSelect={captureSourceSelection}
      // CMT-FR-28: the layer behind this surface takes no pointer event, so a
      // click on a marked passage arrives here. Which passage it was is read
      // from the caret rather than from the target, there being no element under
      // the pointer to name a thread.
      onClick={(e) => {
        if (!railOnSource && !reader) return;
        const at = e.currentTarget.selectionStart;
        const hit = sourceAnchors.find(
          (a) => a.marked && at >= a.start && at <= a.end,
        );
        if (!hit) return;
        showColumn();
        setFocusedThread(hit.threadId);
        // DTV-FR-ELRU: the host's column selects the discussion.
        onHostActivate?.(hit.threadId);
      }}
      // EDT-FR-38: Tab inserts the artifact's indentation convention
      // (STB-FR-21/STB-FR-23) rather than moving focus out of the source
      // surface. The insertion is an ordinary user edit — one step in the
      // artifact's single history (EDT-FR-22), so one undo reverses exactly
      // the inserted whitespace. Choosing the convention is not: it rewrites
      // no line and occupies no position in the history (EDT-FR-23).
      onKeyDown={(e) => {
        // DTV-FR-THTI: a surface that takes no edit leaves Tab to move focus.
        if (blocked) return;
        if (e.key !== "Tab" || e.metaKey || e.ctrlKey || e.altKey) return;
        // Shift+Tab is left to the browser: it is a backwards focus move, and
        // de-indentation is not something EDT-FR-38 asks for.
        if (e.shiftKey) return;
        e.preventDefault();
        if (guarded && holdEdit()) return;
        const el = e.currentTarget;
        const unit = indentUnit(session.indentation);
        const { selectionStart, selectionEnd, value } = el;
        const next =
          value.slice(0, selectionStart) + unit + value.slice(selectionEnd);
        applySourceText(next);
        noteEdit(next, "text", "source");
        // React re-renders from `sourceText`, which resets the caret to the
        // end; put it back just after the inserted unit so typing continues
        // where the user was.
        const caret = selectionStart + unit.length;
        requestAnimationFrame(() => el.setSelectionRange(caret, caret));
      }}
      // EDT-FR-86 / NAW-FR-50: both surfaces accept a pasted or dropped image,
      // the rich one and the raw one, on identical terms — the host is offered
      // it first, and where the host takes it the reference is written at the
      // caret, replacing the selection where there is one.
      onPaste={(e) => {
        if (blocked) return;
        if (takeSourceImage(e.clipboardData, e.currentTarget)) e.preventDefault();
      }}
      onDrop={(e) => {
        if (blocked) return;
        if (takeSourceImage(e.dataTransfer, e.currentTarget)) e.preventDefault();
      }}
      onChange={(e) => {
        // DTV-FR-THTI: a read-only surface applies no change, from any source.
        if (blocked) return;
        // EDT-FR-QXEK: a held change is not applied; the value stays as it was.
        if (guarded && holdEdit()) return;
        applySourceText(e.target.value);
        // EDT-FR-22: source edits share the artifact's single history.
        noteEdit(e.target.value, "text", "source");
      }}
    />
  );
}
