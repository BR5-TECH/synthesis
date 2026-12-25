/**
 * Project settings → **Project Agents** → Delegation (SET-FR-GHNK,
 * SET-FR-LMXP).
 *
 * The time limit of one sub-agent task. It is stored for this project on this
 * machine only and persists at once, outside the section dirty state and the
 * save-before-close sweep.
 */
import { SettingsCard, SettingsError, SettingsRow } from "./settings/SettingsRow";
import { useEffect, useRef, useState } from "react";

import * as api from "../api";
import { isImeComposing } from "../imeComposition";
import { logInfo, logWarn } from "../logging";

/** PSS-FR-RBDQ: the range the backend accepts, in seconds. */
export const MIN_TIME_LIMIT_SECS = 30;
export const MAX_TIME_LIMIT_SECS = 3600;

const RANGE_MESSAGE = `Enter a whole number from ${MIN_TIME_LIMIT_SECS} to ${MAX_TIME_LIMIT_SECS}.`;

function errorText(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

/** SET-FR-GHNK: a whole number of seconds in range, or null. */
export function parseTimeLimit(text: string): number | null {
  if (!/^\d+$/.test(text.trim())) return null;
  const value = Number(text.trim());
  return value >= MIN_TIME_LIMIT_SECS && value <= MAX_TIME_LIMIT_SECS ? value : null;
}

export function ProjectDelegationSettings() {
  const [text, setText] = useState("");
  const [loaded, setLoaded] = useState(false);
  const [rangeError, setRangeError] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  /** The last value the backend stored, which a refusal restores. */
  const stored = useRef<number | null>(null);
  const writes = useRef<Promise<unknown>>(Promise.resolve());

  useEffect(() => {
    let cancelled = false;
    api
      .loadDelegationSettings()
      .then((settings) => {
        if (cancelled) return;
        stored.current = settings.timeLimitSecs;
        setText(String(settings.timeLimitSecs));
        setLoaded(true);
      })
      .catch((e) => {
        if (cancelled) return;
        setError(errorText(e));
        logWarn(["frontend"], "delegation settings could not be read", { error: errorText(e) });
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const commit = () => {
    if (!loaded) return;
    const value = parseTimeLimit(text);
    if (value === null) {
      // SET-FR-GHNK: refused inline and not saved.
      setRangeError(RANGE_MESSAGE);
      return;
    }
    setRangeError(null);
    if (value === stored.current) return;
    setError(null);
    writes.current = writes.current
      .then(() => api.saveDelegationSettings({ timeLimitSecs: value }))
      .then((saved) => {
        stored.current = saved.timeLimitSecs;
        logInfo(["frontend"], "delegation settings saved", {
          timeLimitSecs: saved.timeLimitSecs,
        });
      })
      .catch((e) => {
        setText(String(stored.current));
        setError(errorText(e));
        logWarn(["frontend"], "delegation settings not saved", { error: errorText(e) });
      });
  };

  return (
    <SettingsCard title="Delegation" testId="project-delegation-settings">
      {/* SET-FR-LMXP */}
      <SettingsRow
        setting="project/agents:delegation-time-limit"
        htmlFor="delegation-time-limit"
        noteId="delegation-time-limit-note"
        below={
          <>
            {rangeError && (
              <SettingsError testId="delegation-time-limit-error">{rangeError}</SettingsError>
            )}
            {error && <SettingsError>{error}</SettingsError>}
          </>
        }
      >
        <input
          id="delegation-time-limit"
          data-testid="delegation-time-limit"
          className="input input--number"
          type="text"
          inputMode="numeric"
          value={text}
          disabled={!loaded}
          aria-invalid={rangeError !== null}
          aria-describedby="delegation-time-limit-note"
          onChange={(event) => {
            setText(event.target.value);
            setRangeError(null);
          }}
          onBlur={commit}
          onKeyDown={(event) => {
            if (event.key === "Enter" && !isImeComposing(event)) commit();
          }}
        />
        <span className="set-row__unit">seconds</span>
      </SettingsRow>
    </SettingsCard>
  );
}
