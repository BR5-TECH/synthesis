/**
 * The goal above the project line (`PRL-project-line.md` PRL-FR-HKVW): the
 * short-term goal in the words of the author, which is the focus of
 * `FBR-factory-brief.md`. The author edits it in place, with the items of the
 * plan that it names.
 */
import { useEffect, useRef, useState } from "react";

import * as api from "../../../api";
import { logInfo, logWarn } from "../../../logging";
import { factoryErrorCode, factoryErrorMessage } from "../../../state/factoryErrors";
import type { FactoryBrief } from "../../../types/factoryBrief";
import { isImeComposing, isPostAccelerator } from "../../discussion/composerKeys";

/** FBR-FR-BJEJ. */
const MAX_CHARS = 500;
const MAX_ITEMS = 10;

export function GoalLine({
  focus,
  choices,
  label,
  onSaved,
}: {
  focus: FactoryBrief["focus"];
  /** The milestones and the features of the plan, which the author can name. */
  choices: readonly { id: string; name: string }[];
  label: (id: string) => string;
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

  const save = async () => {
    if (draft === null || busy) return;
    const text = draft.trim();
    setBusy(true);
    setError(null);
    try {
      const brief = await api.setFactoryFocus(text === "" ? null : { text, itemIds: items });
      logInfo(["frontend"], "project goal saved", { removed: text === "" });
      onSaved(brief);
      setDraft(null);
    } catch (e) {
      logWarn(["frontend"], "project goal not saved", { code: factoryErrorCode(e) });
      setError(factoryErrorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  if (draft === null) {
    return (
      <button
        ref={opener}
        type="button"
        className="dash-goal"
        data-empty={focus ? undefined : "true"}
        aria-label={focus ? `Goal: ${focus.text}. Edit` : undefined}
        onClick={() => {
          setItems(focus?.items.map((i) => i.itemId) ?? []);
          setError(null);
          setDraft(focus?.text ?? "");
        }}
      >
        {focus ? focus.text : "Set a goal"}
      </button>
    );
  }
  return (
    <section className="dash-goal__edit" aria-label="Goal">
      <textarea
        className="textarea dash-goal__field"
        aria-label="Goal"
        placeholder="What must be ready next, and when?"
        rows={2}
        maxLength={MAX_CHARS}
        autoFocus
        value={draft}
        onChange={(e) => setDraft(e.target.value)}
        onKeyDown={(e) => {
          if (isImeComposing(e)) return;
          if (e.key === "Escape") {
            e.stopPropagation();
            setDraft(null);
          } else if (isPostAccelerator(e)) {
            e.preventDefault();
            void save();
          }
        }}
      />
      <div className="dash-goal__row">
        {items.map((id) => (
          <span key={id} className="dash-subject">
            {label(id)}
            <button
              type="button"
              aria-label={`Remove ${label(id)}`}
              disabled={busy}
              onClick={() => setItems((held) => held.filter((x) => x !== id))}
            >
              ×
            </button>
          </span>
        ))}
        {choices.length > 0 && (
          <select
            className="select select--sm"
            aria-label="Add an item to the goal"
            value=""
            disabled={busy || items.length >= MAX_ITEMS}
            onChange={(e) => setItems((held) => [...held, e.target.value])}
          >
            <option value="">Add a milestone or a feature…</option>
            {choices
              .filter((c) => !items.includes(c.id))
              .map((c) => (
                <option key={c.id} value={c.id}>
                  {c.name}
                </option>
              ))}
          </select>
        )}
        <span className="dash-goal__acts">
          <button type="button" className="btn btn--ghost btn--sm" disabled={busy} onClick={() => setDraft(null)}>
            Cancel
          </button>
          <button type="button" className="btn btn--primary btn--sm" disabled={busy} onClick={() => void save()}>
            Save
          </button>
        </span>
      </div>
      {error && (
        <p className="dash-goal__error" role="alert">
          {error}
        </p>
      )}
    </section>
  );
}
