/**
 * The focus of the project (`FFL-factory-floor.md` FFL-FR-CAZG): the short-term
 * goals in the words of the author, edited in place.
 */
import { useEffect, useRef, useState } from "react";

import * as api from "../../../api";
import { logInfo, logWarn } from "../../../logging";
import { factoryErrorCode, factoryErrorMessage } from "../../../state/factoryErrors";
import type { FactoryBrief } from "../../../types/factoryBrief";

/** FBR-FR-BJEJ. */
const MAX_CHARS = 500;
const MAX_ITEMS = 10;
export const NO_FOCUS = "Set the goal for the next days…";

export function FocusPart({ focus, choices, label, onOpenItem, onSaved }: {
  focus: FactoryBrief["focus"];
  /** The milestones and the features of the plan, which the author can name. */
  choices: readonly { id: string; name: string }[];
  label: (id: string) => string;
  onOpenItem: (id: string) => void;
  onSaved: (brief: FactoryBrief) => void;
}) {
  const [draft, setDraft] = useState<string | null>(null);
  const [items, setItems] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const opener = useRef<HTMLButtonElement | null>(null);
  const editing = draft !== null;
  // The focus goes back to the opener after the field closes, and not on the first render.
  const wasEditing = useRef(false);
  useEffect(() => {
    if (wasEditing.current && !editing) opener.current?.focus();
    wasEditing.current = editing;
  }, [editing]);

  const edit = () => {
    setItems(focus?.items.map((i) => i.itemId) ?? []);
    setDraft(focus?.text ?? "");
  };

  const save = async () => {
    if (draft === null || busy) return;
    const text = draft.trim();
    setBusy(true);
    setError(null);
    try {
      const brief = await api.setFactoryFocus(text === "" ? null : { text, itemIds: items });
      logInfo(["frontend"], "factory focus saved", { removed: text === "" });
      onSaved(brief);
      setDraft(null);
    } catch (e) {
      logWarn(["frontend"], "factory focus not saved", { code: factoryErrorCode(e) });
      setError(factoryErrorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  if (draft !== null) {
    return (
      <section className="fac-brief__part" aria-label="Focus">
        <textarea
          className="textarea fac-brief__focus-field"
          aria-label="Focus"
          rows={2}
          maxLength={MAX_CHARS}
          autoFocus
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Escape") {
              e.stopPropagation();
              setDraft(null);
            }
            if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) void save();
          }}
        />
        <div className="fac-brief__focus-items">
          {items.map((id) => (
            <button
              key={id}
              type="button"
              className="fac-brief__focus-item"
              aria-label={`Remove ${label(id)}`}
              disabled={busy}
              onClick={() => setItems((held) => held.filter((x) => x !== id))}
            >
              {label(id)} ×
            </button>
          ))}
          <select
            className="select select--sm"
            aria-label="Add an item to the focus"
            value=""
            disabled={busy || items.length >= MAX_ITEMS}
            onChange={(e) => setItems((held) => [...held, e.target.value])}
          >
            <option value="">Add an item…</option>
            {choices
              .filter((c) => !items.includes(c.id))
              .map((c) => (
                <option key={c.id} value={c.id}>
                  {c.name}
                </option>
              ))}
          </select>
        </div>
        {error && (
          <p className="fac-brief__error" role="alert">
            {error}
          </p>
        )}
        <div className="fac-brief__actions">
          <button type="button" className="btn btn--primary btn--sm" disabled={busy} onClick={() => void save()}>
            Save
          </button>
          <button type="button" className="btn btn--ghost btn--sm" disabled={busy} onClick={() => setDraft(null)}>
            Cancel
          </button>
        </div>
      </section>
    );
  }
  if (!focus) {
    return (
      <button ref={opener} type="button" className="fac-brief__focus-empty" onClick={edit}>
        {NO_FOCUS}
      </button>
    );
  }
  return (
    <section className="fac-brief__part" aria-label="Focus">
      <div className="fac-brief__focus">
        <p className="fac-brief__focus-text">{focus.text}</p>
        <button ref={opener} type="button" className="btn btn--ghost btn--sm" onClick={edit}>
          Edit
        </button>
      </div>
      {focus.items.length > 0 && (
        <div className="fac-brief__focus-items">
          {focus.items.map((i) => (
            <button key={i.itemId} type="button" className="fac-brief__focus-item" onClick={() => onOpenItem(i.itemId)}>
              {label(i.itemId)}
              {i.finished ? " ✓ done" : ""}
            </button>
          ))}
        </div>
      )}
    </section>
  );
}
