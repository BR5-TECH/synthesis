/**
 * Project settings → Indexing → **Ticket search** (SET-FR-WZPH through
 * SET-FR-TOYV).
 *
 * The switch of this project, the statement of its risk, and the state of the
 * ticket index. A change persists at once, outside the section dirty state.
 */
import { useCallback, useEffect, useRef, useState } from "react";

import * as api from "../api";
import { onTicketSearchChanged } from "../events";
import { logInfo, logWarn } from "../logging";
import { updateTime } from "../text/ticketIndex";
import type { TicketSearchState } from "../types";
import { SettingsCard, SettingsError, SettingsRow } from "./settings/SettingsRow";

function errorText(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

export function ProjectTicketSearch() {
  const [state, setState] = useState<TicketSearchState | null>(null);
  /** A good read clears the error of a read, and never a refused write. */
  const [readError, setReadError] = useState<string | null>(null);
  const [writeError, setWriteError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  /** The number of the newest request. An older answer is dropped. */
  const latest = useRef(0);

  const read = useCallback(() => {
    const request = ++latest.current;
    api
      .getTicketSearchState()
      .then((next) => {
        if (request !== latest.current) return;
        setState(next);
        setReadError(null);
      })
      .catch((e) => {
        if (request !== latest.current) return;
        setReadError(errorText(e));
        logWarn(["frontend"], "ticket search state could not be read", { error: errorText(e) });
      });
  }, []);

  // SET-FR-TOYV: read on mount, then follow the changes of the index.
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    read();
    void onTicketSearchChanged(read).then((fn) => {
      if (cancelled) fn();
      else unlisten = fn;
    });
    return () => {
      cancelled = true;
      latest.current += 1;
      unlisten?.();
    };
  }, [read]);

  /** SET-FR-WZPH: the switch shows the stored choice, so a refusal keeps it. */
  const choose = (enabled: boolean) => {
    setSaving(true);
    setWriteError(null);
    const request = ++latest.current;
    api
      .setTicketSearchEnabled(enabled)
      .then((next) => {
        if (request === latest.current) setState(next);
        logInfo(["frontend"], "ticket search switch saved", { enabled });
      })
      .catch((e) => {
        setWriteError(errorText(e));
        logWarn(["frontend"], "ticket search switch not saved", { enabled, error: errorText(e) });
      })
      .finally(() => setSaving(false));
  };

  return (
    <SettingsCard testId="project-ticket-search">
      <SettingsRow
        setting="project/indexing:ticket-search"
        htmlFor="ticket-search-switch"
        below={
          <>
            {/* SET-FR-SJZW: the risk, the reach of the choice, and what off does. */}
            <p className="t-ui-xs t-muted">
              Each person who can open an issue can put text in front of the agents, also in
              turns that start by themselves. This choice is for this machine only. Off deletes
              the stored tickets.
            </p>
            {state?.enabled && <IndexState state={state} />}
            {(writeError ?? readError) && <SettingsError>{writeError ?? readError}</SettingsError>}
          </>
        }
      >
        <input
          id="ticket-search-switch"
          className="set-switch"
          type="checkbox"
          role="switch"
          checked={state?.enabled ?? false}
          disabled={state === null}
          // A disabled switch loses the keyboard focus, so a write that runs
          // refuses the next change in place of that.
          aria-busy={saving}
          onChange={(event) => !saving && choose(event.target.checked)}
        />
      </SettingsRow>
    </SettingsCard>
  );
}

/** SET-FR-TOYV: the state of the index while ticket search is on. */
function IndexState({ state }: { state: TicketSearchState }) {
  const count = `${state.ticketCount} ${state.ticketCount === 1 ? "ticket" : "tickets"}`;
  return (
    <div data-testid="ticket-search-state">
      <p className="t-ui-sm">
        {count}. Last successful update: {updateTime(state.lastSuccessAt)}.
      </p>
      <p className="t-ui-xs t-muted">
        {state.complete ? "The index is complete." : "The index is not complete."}
        {state.updating && " An update is running."}
      </p>
      {state.lastError && (
        <SettingsError>The last update failed: {state.lastError.message}</SettingsError>
      )}
    </div>
  );
}
