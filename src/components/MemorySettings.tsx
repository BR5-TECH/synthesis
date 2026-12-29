/**
 * The sections **Memory** and **Project memory** of the Settings window
 * (`specifications/ui/MMU-memory-ui.md` MMU-FR-FFHM to MMU-FR-MHPD): what
 * Gerald remembers, as a list that the author can search, correct, and erase.
 * Each action applies at once.
 */
import { useCallback, useEffect, useRef, useState } from "react";

import * as api from "../api";
import { memoryErrorMessage } from "../api/memory";
import { logInfo, logWarn } from "../logging";
import { formatSectionAddress } from "../settingsWindow";
import type {
  ImportResult,
  MemoryScope,
  MemorySettings as Switches,
  MemoryStatus,
  RecalledEntry,
} from "../types";
import { Icon } from "./icons";
import { LOCAL } from "./memory/facts";
import { MemoryExport } from "./memory/MemoryExport";
import { MemoryImport } from "./memory/MemoryImport";
import { Confirm, EntryForm, EntryRow, useReturnFocus } from "./memory/MemoryRow";
import { usePresentPerson } from "./memory/usePresentPerson";
import { SettingsCard, SettingsError, SettingsRow } from "./settings/SettingsRow";

const STATUSES: { value: MemoryStatus | "all"; label: string }[] = [
  { value: "active", label: "Active" },
  { value: "superseded", label: "Replaced" },
  { value: "retired", label: "Forgotten" },
  { value: "all", label: "All" },
];
/** MMU-FR-PSDP: a memory line asked for one entry. */
export interface MemoryEntryRequest {
  entryId: string;
  nonce: number;
}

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

/** MMU-FR-DNFB: with no token, the memory names nobody. */
function ConnectGithub() {
  const open = () =>
    void api.openSettingsWindow(formatSectionAddress("global", "github")).catch((e) =>
      logWarn(["frontend"], "Settings window could not be opened", { error: String(e) }),
    );
  return (
    <div className="mem-note" data-testid="memory-no-github">
      <span>
        The memory records people as “Me” until GitHub is connected. Connect it, and each decision
        has a name.
      </span>
      <button type="button" className="btn btn--default btn--sm" onClick={open}>
        Connect GitHub
      </button>
    </div>
  );
}

const counted = (count: number, word: string) =>
  `${count} ${count === 1 ? "entry" : "entries"} ${word}`;

/** MMU-FR-BBCO: what an import did, with its undo. */
function ImportDone({
  scope,
  done,
  onUndone,
}: {
  scope: MemoryScope;
  done: ImportResult;
  onUndone: () => void;
}) {
  const [undone, setUndone] = useState<{ undone: number; stayed: number } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const line = useRef<HTMLDivElement>(null);
  useEffect(() => {
    setUndone(null);
    setError(null);
  }, [done]);
  const undo = () => {
    // The action goes away with the answer, and the line stays.
    line.current?.focus();
    setError(null);
    api.undoAgentMemoryImport(scope, done.importId).then(
      (result) => {
        logInfo(["frontend"], "a memory import was undone", { scope, ...result });
        setUndone(result);
        onUndone();
      },
      (e) => setError(memoryErrorMessage(e)),
    );
  };
  const did = [
    counted(done.added, "added"),
    done.updated > 0 && `${done.updated} updated`,
    done.leftOut > 0 && `${done.leftOut} left out, because the memory changed`,
  ].filter(Boolean);
  return (
    <div ref={line} className="mem-done" role="status" tabIndex={-1} data-testid="memory-imported">
      <span>
        {undone === null
          ? `${did.join(", ")}.`
          : undone.stayed === 0
            ? "The import is undone."
            : `The import is undone. ${counted(undone.stayed, "stayed")}, because of a later change.`}
        {error && <SettingsError>{error}</SettingsError>}
      </span>
      {undone === null && (
        <button type="button" className="btn btn--default btn--sm" onClick={undo}>
          Undo import
        </button>
      )}
    </div>
  );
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
  /** MMU-FR-MMEF, MMU-FR-KTYW: the open dialog. */
  const [dialog, setDialog] = useState<"export" | "import" | null>(null);
  const [exported, setExported] = useState<{ path: string; count: number } | null>(null);
  const [imported, setImported] = useState<ImportResult | null>(null);
  const present = usePresentPerson();
  const exportButton = useRef<HTMLButtonElement>(null);
  const importButton = useRef<HTMLButtonElement>(null);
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
        <>
        <button
          ref={importButton}
          type="button"
          className="btn btn--ghost btn--sm"
          disabled={error !== null}
          onClick={() => setDialog("import")}
        >
          Import…
        </button>
        <button
          ref={exportButton}
          type="button"
          className="btn btn--ghost btn--sm"
          disabled={error !== null || total === 0}
          onClick={() => setDialog("export")}
        >
          Export…
        </button>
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
        </>
      }
    >
      {dialog === "export" && (
        <MemoryExport
          scope={scope}
          returnFocus={exportButton.current}
          onClose={() => setDialog(null)}
          onDone={(done) => {
            setDialog(null);
            setExported(done);
          }}
        />
      )}
      {dialog === "import" && (
        <MemoryImport
          scope={scope}
          returnFocus={importButton.current}
          onClose={() => setDialog(null)}
          onDone={(done) => {
            setDialog(null);
            setImported(done);
            read();
          }}
        />
      )}
      {present === LOCAL && <ConnectGithub />}
      {exported && (
        <div className="mem-done" role="status">
          <span>
            {exported.count === 1 ? "1 entry was" : `${exported.count} entries were`} written to{" "}
            {exported.path.split(/[\\/]/).pop()}.
          </span>
        </div>
      )}
      {imported && <ImportDone scope={scope} done={imported} onUndone={read} />}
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
              present={present}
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
