/**
 * One entry of the memory in the Settings (`MMU-memory-ui.md` MMU-FR-ITIE to
 * MMU-FR-MLWU, MMU-FR-HESF to MMU-FR-EANL): its row, its form, and its questions.
 */
import { Fragment, useEffect, useId, useRef, useState } from "react";

import * as api from "../../api";
import { memoryErrorMessage } from "../../api/memory";
import { isImeComposing } from "../../imeComposition";
import { logInfo } from "../../logging";
import type {
  MemoryDraft,
  MemoryEntry,
  MemoryKind,
  MemoryScope,
  MemoryStatus,
  RecalledEntry,
} from "../../types";
import { Icon } from "../icons";
import { MEMORY_KINDS } from "../memoryKinds";
import { SettingsError } from "../settings/SettingsRow";
import { factsOf, isPresent, type Piece, type Present } from "./facts";

const STATUS_WORDS: Record<MemoryStatus, string> = {
  active: "",
  superseded: "Replaced",
  retired: "Forgotten",
};

/** An end date is a day of the calendar, and the same one in each time zone. */
const lastDayOf = (at: string) =>
  new Date(at).toLocaleDateString(undefined, {
    day: "numeric",
    month: "short",
    year: "numeric",
    timeZone: "UTC",
  });

/** MMU-FR-NIAJ: the fields of a new entry, or of one that is edited in place. */
export function EntryForm({
  scope,
  entry,
  onDone,
}: {
  scope: MemoryScope;
  entry: MemoryEntry | null;
  /** With the saved entry, or null for a cancel. */
  onDone: (saved: MemoryEntry | null) => void;
}) {
  const id = useId();
  const [draft, setDraft] = useState<MemoryDraft>({
    kind: entry?.kind ?? (scope === "author" ? "preference" : "decision"),
    title: entry?.title ?? "",
    body: entry?.body ?? "",
    expiresAt: entry?.expiresAt?.slice(0, 10) ?? null,
    tags: entry?.tags ?? [],
    checkAt: entry?.checkAt ?? null,
  });
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const title = useRef<HTMLInputElement>(null);
  const text = useRef<HTMLTextAreaElement>(null);
  useEffect(() => title.current?.focus(), []);

  const save = () => {
    if (busy) return;
    setBusy(true);
    setError(null);
    api
      .saveAgentMemoryEntry(scope, draft, entry?.id ?? null)
      .then((saved) => {
        logInfo(["frontend"], "a memory entry was saved", { scope, isNew: entry === null });
        onDone(saved);
      })
      // MMU-FR-ZNDB: the text stays in the field.
      .catch((e) => {
        setError(memoryErrorMessage(e));
        setBusy(false);
        // WebKit gives a clicked button no focus, and Escape must reach the form.
        text.current?.focus();
      });
  };

  return (
    <form
      className="mem-form"
      aria-label={entry ? `Edit ${entry.title}` : "New entry"}
      onSubmit={(e) => {
        e.preventDefault();
        save();
      }}
      onKeyDown={(e) => {
        if (e.key === "Escape" && !isImeComposing(e)) {
          e.stopPropagation();
          onDone(null);
        }
      }}
    >
      <div className="mem-form__line">
        <select
          className="select select--sm"
          aria-label="Kind"
          value={draft.kind}
          onChange={(e) => setDraft({ ...draft, kind: e.target.value as MemoryKind })}
        >
          {Object.entries(MEMORY_KINDS)
            // MEM-FR-TNXU: the application and the agent write the observations.
            .filter(([value]) => value !== "observation" || entry?.kind === "observation")
            .map(([value, label]) => (
            <option key={value} value={value}>
              {label}
            </option>
          ))}
        </select>
        <input
          ref={title}
          className="input"
          aria-label="Title"
          placeholder="What it is about"
          maxLength={120}
          value={draft.title}
          onChange={(e) => setDraft({ ...draft, title: e.target.value })}
        />
      </div>
      <textarea
        ref={text}
        className="textarea"
        aria-label="Text"
        aria-describedby={error ? `${id}-error` : undefined}
        placeholder="What Gerald must know, in words that make sense later"
        rows={3}
        maxLength={1000}
        value={draft.body}
        onChange={(e) => setDraft({ ...draft, body: e.target.value })}
      />
      {error && (
        <p className="set-error" role="alert" id={`${id}-error`}>
          {error}
        </p>
      )}
      <div className="mem-form__line">
        <label className="mem-form__end">
          True until
          <input
            className="input"
            type="date"
            value={draft.expiresAt ?? ""}
            onChange={(e) => setDraft({ ...draft, expiresAt: e.target.value || null })}
          />
        </label>
        <button type="button" className="btn btn--ghost btn--sm" onClick={() => onDone(null)}>
          Cancel
        </button>
        <button
          type="submit"
          className="btn btn--primary btn--sm"
          disabled={!draft.title.trim() || !draft.body.trim()}
        >
          Save
        </button>
      </div>
    </form>
  );
}

/**
 * MMU-FR-MLWU: a question in the place of the actions that asked it. `Keep`
 * stands last, below the pointer that asked, so that a double click erases
 * nothing.
 */
export function Confirm({
  question,
  action,
  onAnswer,
}: {
  question: string;
  action: string;
  onAnswer: (yes: boolean) => void;
}) {
  const keep = useRef<HTMLButtonElement>(null);
  useEffect(() => keep.current?.focus(), []);
  return (
    <div
      className="mem-confirm"
      role="group"
      aria-label={question}
      onKeyDown={(e) => {
        if (e.key !== "Escape") return;
        e.stopPropagation();
        onAnswer(false);
      }}
    >
      <span>{question}</span>
      <div className="mem-confirm__answers">
        <button type="button" className="btn btn--danger btn--sm" onClick={() => onAnswer(true)}>
          {action}
        </button>
        <button
          ref={keep}
          type="button"
          className="btn btn--default btn--sm mem-confirm__keep"
          onClick={() => onAnswer(false)}
        >
          Keep
        </button>
      </div>
    </div>
  );
}

/**
 * Gives the focus back to the control that opened a form or a question. The
 * control comes back with the change of mode, so the focus waits for it.
 */
export function useReturnFocus<Mode extends string>(mode: Mode | "read") {
  const controls = useRef(new Map<string, HTMLButtonElement | null>());
  const before = useRef(mode);
  useEffect(() => {
    if (mode === "read" && before.current !== "read") {
      controls.current.get(before.current)?.focus();
    }
    before.current = mode;
  }, [mode]);
  return (name: Mode) => (control: HTMLButtonElement | null) => {
    controls.current.set(name, control);
  };
}

export function EntryRow({
  scope,
  recalled,
  present,
  shown,
  onChanged,
  onErased,
}: {
  scope: MemoryScope;
  recalled: RecalledEntry;
  /** MMU-FR-GFME. */
  present: Present;
  /** MMU-FR-PSDP: this entry was asked for. */
  shown: boolean;
  onChanged: () => void;
  onErased: () => void;
}) {
  const { entry, needsCheck, checkDue, checked } = recalled;
  const [mode, setMode] = useState<"read" | "edit" | "erase">("read");
  const [error, setError] = useState<string | null>(null);
  const row = useRef<HTMLLIElement>(null);
  const opener = useReturnFocus<"edit" | "erase">(mode);
  const active = entry.status === "active";

  useEffect(() => {
    if (!shown) return;
    row.current?.scrollIntoView?.({ block: "center" });
    row.current?.focus({ preventScroll: true });
  }, [shown]);

  const run = (call: Promise<unknown>, done = onChanged) => {
    setError(null);
    call.then(done).catch((e) => setError(memoryErrorMessage(e)));
  };

  if (mode === "edit") {
    return (
      <li className="mem-row">
        <EntryForm
          scope={scope}
          entry={entry}
          onDone={(saved) => {
            setMode("read");
            if (saved) onChanged();
          }}
        />
      </li>
    );
  }
  const facts: Piece[][] = [
    ...factsOf(recalled, present),
    ...(entry.expiresAt ? [[`True until ${lastDayOf(entry.expiresAt)}`]] : []),
    ...(entry.discussionId ? [["It comes from a discussion"]] : []),
    ...(active ? [] : [[STATUS_WORDS[entry.status]]]),
  ];
  // MMU-FR-TTMD.
  const isFine = !checkDue && needsCheck.length === 0;
  const confirmed = checked !== null && isPresent(checked.actor, present) && isFine;
  return (
    <li
      ref={row}
      className="mem-row"
      tabIndex={-1}
      data-testid="memory-row"
      data-status={entry.status}
      data-shown={shown || undefined}
    >
      <div className="mem-row__text">
        <div className="mem-row__title">
          <span className="mem-row__kind">{MEMORY_KINDS[entry.kind]}</span>
          {entry.title}{" "}
          {entry.tags.length > 0 && (
            <span className="mem-tags">
              {entry.tags.map((tag) => (
                <span key={tag} className="mem-tag">
                  {tag}
                </span>
              ))}
            </span>
          )}
        </div>
        <div className="mem-row__body">{entry.body}</div>
        <div className="mem-row__facts">
          {facts.map((sentence, at) => (
            <Fragment key={at}>
              {sentence.map((piece, i) =>
                typeof piece === "string" ? piece : <b key={i}>{piece.name}</b>,
              )}
              {at < facts.length - 1 ? ". " : "."}
            </Fragment>
          ))}
        </div>
        {checkDue && entry.checkAt && (
          <div className="mem-row__check">
            <Icon.Warning size={12} aria-hidden="true" />
            Check this again: the date was {lastDayOf(entry.checkAt)}
          </div>
        )}
        {needsCheck.map((source) => (
          <div key={`${source.kind}:${source.ref}`} className="mem-row__check">
            <Icon.Warning size={12} aria-hidden="true" />
            {source.state === "gone" ? "Source is gone" : "Source changed"}: {source.ref}
          </div>
        ))}
        {error && <SettingsError>{error}</SettingsError>}
      </div>
      {mode === "erase" ? (
        <Confirm
          question="Erase it for good? This can not be undone."
          action="Erase"
          onAnswer={(yes) => {
            setMode("read");
            if (yes) run(api.eraseAgentMemory(scope, entry.id), onErased);
          }}
        />
      ) : (
        <div className="mem-row__actions">
          {active && (
            <>
              {!confirmed && (
                <button
                  type="button"
                  className="btn btn--ghost btn--sm"
                  aria-label={`Confirm ${entry.title}`}
                  title="You read it, and it is true"
                  onClick={() => {
                    // The action goes away with the answer, and the row stays.
                    row.current?.focus({ preventScroll: true });
                    run(api.confirmAgentMemoryEntry(scope, entry.id));
                  }}
                >
                  Confirm
                </button>
              )}
              <button
                type="button"
                className="btn btn--ghost btn--sm"
                aria-pressed={entry.pinned}
                aria-label={`Pin ${entry.title}`}
                title="A pinned entry stays when the memory is full"
                onClick={() => run(api.pinAgentMemoryEntry(scope, entry.id, !entry.pinned))}
              >
                {entry.pinned ? "Pinned" : "Pin"}
              </button>
              <button
                ref={opener("edit")}
                type="button"
                className="btn btn--ghost btn--sm"
                aria-label={`Edit ${entry.title}`}
                onClick={() => setMode("edit")}
              >
                Edit
              </button>
            </>
          )}
          <button
            ref={opener("erase")}
            type="button"
            className="btn btn--ghost btn--icon btn--sm"
            aria-label={`Erase ${entry.title}`}
            title="Erase"
            onClick={() => setMode("erase")}
          >
            <Icon.X size={12} />
          </button>
        </div>
      )}
    </li>
  );
}
