/**
 * The sections **Memory** and **Project memory** of the Settings window
 * (`specifications/ui/MMU-memory-ui.md` MMU-FR-FFHM to MMU-FR-ZNDB): what
 * Gerald remembers, as a list that the author can search, correct, and erase.
 * Each action applies at once.
 */
import { useCallback, useEffect, useId, useRef, useState } from "react";

import * as api from "../api";
import { memoryErrorMessage } from "../api/memory";
import { isImeComposing } from "../imeComposition";
import { logInfo, logWarn } from "../logging";
import type {
  MemoryDraft,
  MemoryEntry,
  MemoryKind,
  MemoryScope,
  MemorySettings as Switches,
  MemoryStatus,
  RecalledEntry,
} from "../types";
import { Icon } from "./icons";
import { SettingsCard, SettingsError, SettingsRow } from "./settings/SettingsRow";

const KINDS: Record<MemoryKind, string> = {
  preference: "Preference",
  decision: "Decision",
  fact: "Fact",
  practice: "Practice",
  observation: "Observation",
};
const STATUSES: { value: MemoryStatus | "all"; label: string }[] = [
  { value: "active", label: "Active" },
  { value: "superseded", label: "Replaced" },
  { value: "retired", label: "Forgotten" },
  { value: "all", label: "All" },
];
const STATUS_WORDS: Record<MemoryStatus, string> = {
  active: "",
  superseded: "Replaced",
  retired: "Forgotten",
};

/** MMU-FR-PSDP: a memory line asked for one entry. */
export interface MemoryEntryRequest {
  entryId: string;
  nonce: number;
}

const DAY = { day: "numeric", month: "short", year: "numeric" } as const;
const dayOf = (at: string) => new Date(at).toLocaleDateString(undefined, DAY);
/** An end date is a day of the calendar, and the same one in each time zone. */
const lastDayOf = (at: string) =>
  new Date(at).toLocaleDateString(undefined, { ...DAY, timeZone: "UTC" });

/** The two switches (MMU-FR-CNEW). */
function MemorySwitches() {
  const [stored, setStored] = useState<Switches | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let live = true;
    api
      .loadAgentMemorySettings()
      .then((settings) => live && setStored(settings))
      .catch((e) => live && setError(memoryErrorMessage(e)));
    return () => {
      live = false;
    };
  }, []);

  const save = (next: Switches) => {
    const before = stored;
    setStored(next);
    setError(null);
    api.saveAgentMemorySettings(next).catch((e) => {
      setStored(before);
      setError(memoryErrorMessage(e));
      logWarn(["frontend"], "the memory settings were not saved", { error: String(e) });
    });
  };

  return (
    <SettingsCard testId="memory-switches">
      <SettingsRow setting="global/memory:remember" htmlFor="memory-remember">
        <input
          id="memory-remember"
          className="set-switch"
          type="checkbox"
          checked={stored?.enabled ?? true}
          disabled={stored === null}
          onChange={(e) => stored && save({ ...stored, enabled: e.target.checked })}
        />
      </SettingsRow>
      <SettingsRow
        setting="global/memory:review"
        htmlFor="memory-review"
        below={error && <SettingsError>{error}</SettingsError>}
      >
        <input
          id="memory-review"
          className="set-switch"
          type="checkbox"
          checked={(stored?.review ?? true) && (stored?.enabled ?? true)}
          disabled={!stored?.enabled}
          onChange={(e) => stored && save({ ...stored, review: e.target.checked })}
        />
      </SettingsRow>
    </SettingsCard>
  );
}

/** MMU-FR-NIAJ: the fields of a new entry, or of one that is edited in place. */
function EntryForm({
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
          {Object.entries(KINDS)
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
function Confirm({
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
function useReturnFocus<Mode extends string>(mode: Mode | "read") {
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

function EntryRow({
  scope,
  recalled,
  shown,
  onChanged,
  onErased,
}: {
  scope: MemoryScope;
  recalled: RecalledEntry;
  /** MMU-FR-PSDP: this entry was asked for. */
  shown: boolean;
  onChanged: () => void;
  onErased: () => void;
}) {
  const { entry, needsCheck } = recalled;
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
  const facts = [
    `Confirmed ${dayOf(entry.confirmedAt)}`,
    entry.expiresAt && `true until ${lastDayOf(entry.expiresAt)}`,
    entry.discussionId && "from a discussion",
    STATUS_WORDS[entry.status],
  ].filter(Boolean);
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
          <span className="mem-row__kind">{KINDS[entry.kind]}</span>
          {entry.title}
        </div>
        <div className="mem-row__body">{entry.body}</div>
        <div className="mem-row__facts">{facts.join(", ")}</div>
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

/** MMU-FR-MLWU: what **Erase all** removes, of `total` entries with `active` ones. */
function eraseAllQuestion(scope: MemoryScope, active: number, total: number): string {
  const entries = total === 1 ? "the one entry" : `all ${total} entries`;
  const others = active < total ? ", also the replaced and forgotten ones" : "";
  const parts = [
    total > 0 && `${entries}${others}`,
    scope === "project" && "the record of recent work",
  ].filter(Boolean);
  return `Erase ${parts.join(", and ")}? This can not be undone.`;
}

/** MMU-FR-FFHM: the entries of one scope. */
function MemoryList({
  scope,
  request,
}: {
  scope: MemoryScope;
  request: MemoryEntryRequest | null;
}) {
  const [query, setQuery] = useState("");
  const [status, setStatus] = useState<MemoryStatus | "all">(request ? "all" : "active");
  const [entries, setEntries] = useState<RecalledEntry[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  /** MMU-FR-MLWU: how many entries the section has, whatever their status. */
  const [total, setTotal] = useState(0);
  const [mode, setMode] = useState<"read" | "add" | "erase">("read");
  const latest = useRef(0);
  const add = useRef<HTMLButtonElement | null>(null);
  const opener = useReturnFocus<"add" | "erase">(mode);

  // MMU-FR-PSDP: the entry can have any status, and no search hides it.
  const asked = useRef(request?.nonce ?? null);
  useEffect(() => {
    if (!request || request.nonce === asked.current) return;
    asked.current = request.nonce;
    setQuery("");
    setStatus("all");
  }, [request]);

  const read = useCallback(() => {
    const own = ++latest.current;
    Promise.all([
      api.listAgentMemory(scope, status === "all" ? null : status, query),
      api.listAgentMemory(scope, null, ""),
    ])
      .then(([list, all]) => {
        if (own !== latest.current) return;
        setEntries(list ?? []);
        setTotal(all?.length ?? 0);
        setError(null);
      })
      .catch((e) => {
        if (own !== latest.current) return;
        setEntries([]);
        setError(memoryErrorMessage(e));
      });
  }, [scope, status, query]);
  useEffect(read, [read]);
  useEffect(() => {
    const listening = api.onAgentMemoryChanged((change) => {
      if (change.scope === scope) read();
    });
    return () => {
      void listening.then((stop) => stop()).catch(() => undefined);
    };
  }, [scope, read]);
  // An answer that comes after the unmount changes nothing.
  useEffect(
    () => () => {
      latest.current += 1;
    },
    [],
  );

  const filtered = query.trim() !== "" || status !== "active";
  const count = entries?.length ?? 0;
  const erased = () => {
    add.current?.focus();
    read();
  };
  const addButton = opener("add");
  return (
    <SettingsCard
      testId="memory-list"
      title={scope === "author" ? "What Gerald knows about you" : "What Gerald knows about this project"}
      action={
        <button
          ref={(control) => {
            add.current = control;
            addButton(control);
          }}
          type="button"
          className="btn btn--default btn--sm"
          disabled={mode === "add" || error !== null}
          onClick={() => setMode("add")}
        >
          <Icon.Plus size={12} /> Add
        </button>
      }
    >
      <div className="mem-filter">
        <input
          className="input"
          type="search"
          aria-label="Search the memory"
          placeholder="Search"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
        <select
          className="select select--sm"
          aria-label="Status"
          value={status}
          onChange={(e) => setStatus(e.target.value as MemoryStatus | "all")}
        >
          {STATUSES.map(({ value, label }) => (
            <option key={value} value={value}>
              {label}
            </option>
          ))}
        </select>
      </div>
      {mode === "add" && (
        <div className="mem-row">
          <EntryForm
            scope={scope}
            entry={null}
            onDone={(saved) => {
              setMode("read");
              if (saved) read();
            }}
          />
        </div>
      )}
      {error && <SettingsError testId="memory-error">{error}</SettingsError>}
      {entries === null && <div className="set-empty set-loading">Loading…</div>}
      {entries !== null && !error && count === 0 && mode !== "add" && (
        // MMU-FR-QZOZ.
        <div className="set-empty" data-testid="memory-empty">
          {filtered
            ? "No entry matches."
            : scope === "author"
              ? "Nothing yet. Tell Gerald how you like to work, or add it here. It stays on this computer."
              : "Nothing yet. Gerald keeps the decisions that you make in discussions. They stay on this computer."}
        </div>
      )}
      {entries !== null && count > 0 && (
        <ul className="mem-list">
          {entries.map((recalled) => (
            <EntryRow
              key={recalled.entry.id}
              scope={scope}
              recalled={recalled}
              shown={request?.entryId === recalled.entry.id}
              onChanged={read}
              onErased={erased}
            />
          ))}
        </ul>
      )}
      {/* The record of recent work can hold turns while no entry stands. */}
      {entries !== null && !error && (total > 0 || scope === "project") && !filtered && (
        <div className="mem-foot">
          {mode === "erase" ? (
            <Confirm
              question={eraseAllQuestion(scope, count, total)}
              action="Erase all"
              onAnswer={(yes) => {
                setMode("read");
                if (!yes) return;
                api
                  .eraseAgentMemory(scope, null)
                  .then(erased)
                  .catch((e) => setError(memoryErrorMessage(e)));
              }}
            />
          ) : (
            <button
              ref={opener("erase")}
              type="button"
              className="btn btn--ghost btn--sm"
              onClick={() => setMode("erase")}
            >
              Erase all
            </button>
          )}
        </div>
      )}
    </SettingsCard>
  );
}

export function MemorySettings({
  scope,
  request = null,
}: {
  scope: MemoryScope;
  request?: MemoryEntryRequest | null;
}) {
  return (
    <>
      {scope === "author" && <MemorySwitches />}
      <MemoryList scope={scope} request={request} />
    </>
  );
}
