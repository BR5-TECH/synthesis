/**
 * The assisted work controls of the Implementation section of Project settings
 * (`../../specifications/ui/SET-project-settings.md` SET-FR-QDJW, SET-FR-LPRA,
 * SET-FR-BZEV).
 *
 * The toggle and the slider persist at once, so they hold no dirty state. Writes
 * go one after another, so quick changes are all kept.
 */

import { useCallback, useEffect, useRef, useState } from "react";

import * as api from "../api";
import { errorLogCode } from "../errorLogCode";
import { logInfo, logWarn } from "../logging";
import type { AssistedWorkAvailability, ProjectConfigPatch } from "../types";

export const ATTEMPTS_MIN = 1;
export const ATTEMPTS_MAX = 10;
export const ATTEMPTS_DEFAULT = 3;

/** SET-FR-BZEV: why assisted work cannot run, in words. */
const UNAVAILABLE_WORDS: Record<NonNullable<AssistedWorkAvailability["reason"]>, string> = {
  no_github_token: "Assisted work is unavailable: no GitHub token is set for this project.",
  no_agent: "Assisted work is unavailable: no coding agent is configured.",
};

interface Stored {
  enabled: boolean;
  /** `null` is unset, which takes the default. */
  attempts: number | null;
}

export function AssistedWorkSettings() {
  const [stored, setStored] = useState<Stored>();
  const [unavailable, setUnavailable] = useState<AssistedWorkAvailability["reason"]>(null);
  /** The value while the slider moves, so a drag does not write each step. */
  const [draft, setDraft] = useState<number | null>(null);
  const [error, setError] = useState("");
  const [loadError, setLoadError] = useState(false);
  const chain = useRef<Promise<unknown>>(Promise.resolve());

  useEffect(() => {
    let cancelled = false;
    api
      .loadProjectConfig()
      .then((config) => {
        if (cancelled) return;
        setStored({
          enabled: config.assistedWork ?? false,
          attempts: config.assistAttempts ?? null,
        });
      })
      .catch((reason: unknown) => {
        logWarn(["frontend"], "the assisted work settings could not be read", {
          code: errorLogCode(reason),
        });
        if (!cancelled) setLoadError(true);
      });
    api
      .getAssistedWorkAvailability()
      .then((answer) => {
        if (!cancelled) setUnavailable(answer?.reason ?? null);
      })
      .catch((reason: unknown) => {
        logWarn(["frontend"], "the availability of assisted work could not be read", {
          code: errorLogCode(reason),
        });
      });
    return () => {
      cancelled = true;
    };
  }, []);

  /** Persist one setting. A refused write keeps the previous value. */
  const persist = useCallback((patch: ProjectConfigPatch, apply: (held: Stored) => Stored) => {
    setError("");
    chain.current = chain.current.then(async () => {
      try {
        const current = await api.loadProjectConfig();
        await api.saveProjectConfig({ lineEndings: current.lineEndings, ...patch });
        logInfo(["frontend"], "an assisted work setting was saved", {
          setting: Object.keys(patch).join(","),
        });
        setStored((held) => (held ? apply(held) : held));
      } catch (reason) {
        logWarn(["frontend"], "an assisted work setting was not saved", {
          code: errorLogCode(reason),
        });
        setError("The setting was not saved.");
      }
    });
  }, []);

  if (loadError) {
    return (
      <p className="picker-error" style={{ display: "block", marginTop: 20 }}>
        ✗ The assisted work settings could not be read.
      </p>
    );
  }

  const attempts = draft ?? stored?.attempts ?? ATTEMPTS_DEFAULT;
  const commit = () => {
    if (draft === null) return;
    const value = draft;
    setDraft(null);
    persist({ assistAttempts: value }, (held) => ({ ...held, attempts: value }));
  };
  const loading = stored === undefined;

  return (
    <div data-testid="assisted-work-settings" style={{ marginTop: 24, maxWidth: 520 }}>
      <label style={{ display: "flex", alignItems: "center", gap: 10 }}>
        <input
          type="checkbox"
          role="switch"
          data-testid="assisted-work-toggle"
          checked={stored?.enabled ?? false}
          disabled={loading || unavailable !== null}
          aria-describedby="assisted-work-note"
          onChange={(e) => {
            const enabled = e.target.checked;
            persist({ assistedWork: enabled }, (held) => ({ ...held, enabled }));
          }}
        />
        <span>Assisted work</span>
      </label>
      <p id="assisted-work-note" className="t-ui-xs t-muted" style={{ marginTop: 6 }}>
        The application watches the pull request of each run that waits. It
        updates a branch that must be up to date, and it starts an agent to fix
        a failed check or a merge conflict. It never merges the pull request,
        and it does not react to comments or reviews.
      </p>
      {unavailable && (
        <p className="t-ui-xs" role="status" data-testid="assisted-work-unavailable">
          {UNAVAILABLE_WORDS[unavailable]}
        </p>
      )}
      <label className="t-label" htmlFor="assist-attempts" style={{ display: "block", marginTop: 16 }}>
        Attempts per PR — {loading ? "…" : attempts}
      </label>
      <input
        id="assist-attempts"
        type="range"
        data-testid="assist-attempts"
        min={ATTEMPTS_MIN}
        max={ATTEMPTS_MAX}
        step={1}
        value={attempts}
        disabled={loading}
        onChange={(e) => setDraft(Number(e.target.value))}
        onPointerUp={commit}
        onKeyUp={commit}
        onBlur={commit}
        style={{ display: "block", width: "100%", marginTop: 8, accentColor: "var(--accent)" }}
      />
      <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
        <span className="t-ui-xs t-muted" style={{ flex: 1 }}>
          {ATTEMPTS_MIN} – {ATTEMPTS_MAX}. The default is {ATTEMPTS_DEFAULT}.
        </span>
        <button
          type="button"
          className="btn btn--ghost btn--sm"
          data-testid="assist-attempts-reset"
          aria-label="Reset Attempts per PR to default"
          disabled={loading || stored?.attempts === null}
          onClick={() => persist({ assistAttempts: null }, (held) => ({ ...held, attempts: null }))}
        >
          Reset to default
        </button>
      </div>
      {error && (
        <p className="t-ui-xs" role="alert" style={{ marginTop: 6, color: "var(--danger)" }}>
          {error}
        </p>
      )}
    </div>
  );
}
