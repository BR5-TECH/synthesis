/**
 * MIV-FR-XMMS: the text column of the issue view: the title, renamed in place,
 * the error text, the description with its editor, and what the host adds
 * below it.
 */
import { isImeComposing } from "../../../imeComposition";
import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";

import { Icon } from "../../icons";
import { MarkdownField, type MarkdownMode } from "../../MarkdownField";
import { usePlanProperties } from "../properties/context";
import { PropertyProblem } from "../properties/PropertyRow";
import type { IssueViewProps } from "./IssueView";
import { IssueMarkdown } from "./IssueMarkdown";

/**
 * MIV-FR-DXPQ / MIV-FR-SWZY / MIV-FR-BEZE: the title, renamed in place. Enter
 * and a blur keep the new name, Escape cancels it, and a close of the view
 * keeps a rename in progress.
 */
function TitleField({
  name,
  onRename,
  onEnd,
}: {
  name: string;
  onRename: (name: string) => void;
  onEnd: () => void;
}) {
  const [text, setText] = useState(name);
  const latest = useRef({ text, name, onRename, done: false });
  latest.current = { ...latest.current, text, name, onRename };
  const finish = (keep: boolean) => {
    if (latest.current.done) return;
    latest.current.done = true;
    const value = latest.current.text.trim();
    if (keep && value !== "" && value !== latest.current.name) latest.current.onRename(value);
    onEnd();
  };
  useEffect(() => {
    // StrictMode runs the effect twice: a simulated unmount must not end the field.
    latest.current.done = false;
    return () => {
      const l = latest.current;
      if (l.done) return;
      l.done = true;
      const value = l.text.trim();
      if (value !== "" && value !== l.name) l.onRename(value);
    };
  }, []);
  return (
    <input
      className="miv-title miv-title--edit input"
      aria-label="Item name"
      autoFocus
      value={text}
      onChange={(e) => setText(e.target.value)}
      onBlur={() => finish(true)}
      onKeyDown={(e) => {
        if (e.key === "Enter" && !isImeComposing(e)) finish(true);
        if (e.key === "Escape" && !isImeComposing(e)) {
          e.stopPropagation();
          finish(false);
        }
      }}
    />
  );
}

export function IssueMain(props: IssueViewProps) {
  const { item, facts, inert, texts } = props;
  const [renaming, setRenaming] = useState(false);
  const [editing, setEditing] = useState(() => texts.get(item.id) !== undefined);
  // MIV-FR-YPWK: when a rename or an edit ends, the focus goes back to the
  // view, so Escape still reaches it.
  const column = useRef<HTMLDivElement>(null);
  const ended = useRef(false);
  useEffect(() => {
    if (renaming || editing || !ended.current) return;
    ended.current = false;
    column.current?.closest<HTMLElement>(".miv-sheet")?.focus({ preventScroll: true });
  }, [renaming, editing]);
  const writing = editing && !inert;
  /** Where the save bar stands: below the text, and not in what scrolls. */
  const [bar, setBar] = useState<HTMLDivElement | null>(null);
  return (
    <div ref={column} className="miv-main" data-testid="miv-main">
      <div className="miv-main__scroll">
        <div className="miv-main__inner">
          <div className="miv-title-row">
            {renaming && !inert ? (
              <TitleField
                name={item.name}
                onRename={props.onRenameTo}
                onEnd={() => {
                  ended.current = true;
                  setRenaming(false);
                }}
              />
            ) : (
              <h2 className="miv-title" data-testid="miv-title">
                <button
                  type="button"
                  className="miv-title__button"
                  title="Rename"
                  disabled={inert}
                  onClick={() => setRenaming(true)}
                >
                  {item.name || <span className="flow-placeholder">Unnamed</span>}
                </button>
              </h2>
            )}
            {!writing && (
              <button
                type="button"
                className="btn btn--ghost btn--sm btn--icon miv-icon"
                aria-label="Edit description"
                title="Edit description"
                disabled={inert}
                onClick={() => setEditing(true)}
              >
                <Icon.Edit size={14} />
              </button>
            )}
          </div>
          <PropertyProblem itemId={item.id} field="title" name="The title" valueText={(t) => (t ? `“${t}”` : "no title")} />
          {facts.error && (
            <div className="flow-panel__error miv-error" role="alert" data-testid="flow-panel-error">
              {facts.error}
            </div>
          )}
          {!writing && (
            <section className="miv-section miv-desc" aria-label="Description" data-testid="flow-description-section">
              {item.description ? (
                <IssueMarkdown body={item.description} testId={`flow-item-description-${item.id}`} />
              ) : (
                <div className="flow-panel__empty">No description.</div>
              )}
            </section>
          )}
          {writing && (
            <DescriptionEditor
              {...props}
              bar={bar}
              onEnd={() => {
                ended.current = true;
                setEditing(false);
              }}
            />
          )}
          {!writing && props.parts.below}
        </div>
      </div>
      <div ref={setBar} />
    </div>
  );
}

/**
 * MIV-FR-PUEB .. MIV-FR-LSAS: the editor of the description and its save bar.
 * The text that is not saved lives in the host (`texts`), so a lens switch and
 * the review sheet keep it.
 */
function DescriptionEditor({
  item,
  texts,
  handlers,
  approved,
  bar,
  onEnd,
}: IssueViewProps & { bar: HTMLElement | null; onEnd: () => void }) {
  const plan = usePlanProperties();
  // The text that the author started from is what a save compares with (GDP-FR-GBDF).
  const [base] = useState(() => texts.get(item.id)?.base ?? item.description ?? "");
  const [text, setText] = useState(() => texts.get(item.id)?.text ?? base);
  const [mode, setMode] = useState<MarkdownMode>("rich");
  const [sent, setSent] = useState(false);
  const changed = text !== base;
  const change = (next: string) => {
    setText(next);
    if (next === base) texts.delete(item.id);
    else texts.set(item.id, { text: next, base });
  };
  const end = () => {
    texts.delete(item.id);
    onEnd();
  };
  const state = plan?.stateOf(item.id, "description");
  const saving = sent && state?.phase === "saving";
  const save = () => {
    if (saving) return;
    if (!changed) {
      end();
      return;
    }
    if (!plan) {
      handlers.onDescribe(text);
      end();
      return;
    }
    setSent(true);
    plan.describe(item.id, text, base);
  };
  // MIV-FR-DGAJ: a save that lands closes the editor. A refusal keeps it.
  useEffect(() => {
    if (sent && state?.phase === "saved") end();
    // `end` closes over nothing that changes while the editor stands.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [sent, state]);

  return (
    <div
      className="miv-editor"
      data-testid="miv-description-editor"
      // In the capture phase: the rich text has a use of its own for this key.
      onKeyDownCapture={(e) => {
        if (e.key !== "Enter" || !(e.metaKey || e.ctrlKey) || isImeComposing(e)) return;
        e.preventDefault();
        e.stopPropagation();
        save();
      }}
      onKeyDown={(e) => {
        // MIV-FR-SWZY: Escape loses no text and closes no view.
        if (e.key === "Escape") e.stopPropagation();
      }}
    >
      <MarkdownField value={text} onChange={change} mode={mode} label="Description" />
      {bar &&
        createPortal(
      <div className="miv-bar" data-testid="miv-save-bar">
        {sent && (
          <PropertyProblem
            itemId={item.id}
            field="description"
            name="The description"
            valueText={(value) => (value === null ? "no description" : value === text ? "this description" : "another description")}
          />
        )}
        <div className="miv-bar__row">
          <span className="miv-bar__state" role="status">
            {changed ? "Unsaved changes" : "No changes yet"}
            {changed && approved && (
              <span className="miv-bar__note">This item is approved. A new description needs a new approval.</span>
            )}
          </span>
          <button
            type="button"
            className="btn btn--ghost btn--sm"
            aria-pressed={mode === "source"}
            onClick={() => setMode(mode === "source" ? "rich" : "source")}
          >
            Source
          </button>
          <button type="button" className="btn btn--ghost btn--sm" onClick={end}>
            Cancel
          </button>
          <button type="button" className="btn btn--primary btn--sm" disabled={saving} onClick={save}>
            {saving ? "Saving…" : plan ? `Save to ${plan.tracker}` : "Save"}
          </button>
        </div>
      </div>,
          bar,
        )}
    </div>
  );
}
