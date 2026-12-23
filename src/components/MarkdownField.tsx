/**
 * MIV-FR-PUEB: an editor of one Markdown text that is no file: the rich text
 * of the Editor, and the source in a plain field. The full Editor needs an
 * artifact and its session, so this field takes the extension set of the
 * Editor alone (`markdownFidelity.ts`), with an undo history of its own.
 *
 * It reports a change only where the author made one: to open the field, or to
 * change the mode, rewrites no character (EDT-FR-66).
 */
import { useEffect, useRef } from "react";
import { EditorContent, useEditor } from "@tiptap/react";

import { getMarkdown, markdownExtensions } from "./markdownFidelity";

export type MarkdownMode = "rich" | "source";

export function MarkdownField({
  value,
  onChange,
  mode,
  label,
  className = "",
}: {
  value: string;
  onChange: (text: string) => void;
  mode: MarkdownMode;
  /** The accessible name of the field. */
  label: string;
  className?: string;
}) {
  const latest = useRef(onChange);
  latest.current = onChange;
  /** The text that the rich editor holds, as this field knows it. */
  const held = useRef(value);
  const source = useRef<HTMLTextAreaElement>(null);

  const editor = useEditor({
    extensions: markdownExtensions([], { diagramEditor: false, undoRedo: true }),
    content: value,
    editorProps: { attributes: { class: "doc miv-body md-field__doc", role: "textbox", "aria-label": label } },
    onUpdate: ({ editor: now, transaction }) => {
      if (!transaction.docChanged) return;
      const text = getMarkdown(now);
      held.current = text;
      latest.current(text);
    },
  });

  useEffect(() => {
    if (!editor || mode !== "rich") {
      if (mode === "source") source.current?.focus({ preventScroll: true });
      return;
    }
    // The source changed since the rich text last showed.
    if (held.current !== value) {
      held.current = value;
      editor.commands.setContent(value, { emitUpdate: false });
    }
    // Not the `focus` command: in WebKit it moves the DOM focus inside its own
    // transaction, the focus dispatches another one, and the editor throws.
    editor.view.dom.focus({ preventScroll: true });
    // Only a change of the mode moves the text over and takes the focus.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [editor, mode]);

  return (
    <div className={`md-field ${className}`.trim()} data-mode={mode}>
      <div hidden={mode !== "rich"}>
        <EditorContent editor={editor} />
      </div>
      {mode === "source" && (
        <textarea
          ref={source}
          className="input md-field__source"
          aria-label={label}
          spellCheck={false}
          value={value}
          onChange={(e) => onChange(e.target.value)}
        />
      )}
    </div>
  );
}
