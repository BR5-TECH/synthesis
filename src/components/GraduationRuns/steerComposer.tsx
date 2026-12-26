/**
 * The steer composer, the pending rows, and the Author steering section of the
 * run steering part (`../../../specifications/ui/RSG-run-steering.md`
 * RSG-FR-CHUQ, RSG-FR-ZRVF, RSG-FR-SMOD, RSG-FR-PLXY, RSG-FR-XAEI,
 * RSG-FR-FWUN, RSG-FR-ERBM).
 *
 * Every text renders as React text, so a message is always escaped.
 */

import { useEffect, useId, useRef, useState, type KeyboardEvent } from "react";

import * as api from "../../api";
import { logInfo, logWarn } from "../../logging";
import { isMacPlatform } from "../../platform";
import { useDefaultAgentName } from "../../state/defaultAgentName";
import {
  firstLine,
  pendingModeWords,
  STEERING_TEXT_LIMIT,
  steeringCounterShows,
  steeringLength,
  steeringModeWords,
  steeringRefusalWords,
  steeringSendable,
  steeringStateWords,
  steeringTurnWords,
} from "../../state/graduation";
import type { SteeringEntry, SteeringMode } from "../../types";
import { clockOf } from "../AgentActivityLine";
import { focusIsDropped } from "./steeringFocus";

/** RSG-FR-CHUQ: the placeholder of the field. */
export const STEER_PLACEHOLDER = "Tell the agent what to change…";

/** RSG-FR-XAEI: the line a live CLI turn shows in the composer's place. */
export const STEERING_NEEDS_PROTOCOL =
  "Steering needs an ACP or A2A backend. Choose one for the stage in Project settings → Implementation.";

/** The field grows to six lines and then scrolls (RSG layout notes). */
const MIN_ROWS = 2;
const MAX_ROWS = 6;

/** RST-FR-MWAE: the reason codes are the first word of a refusal. */
const codeOf = (error: unknown): string => String(error).split(":")[0].trim();

interface SteerComposerProps {
  runId: string;
  /**
   * RSG-FR-MOJT: `on_read` gives one Send button, which sends `after_step`,
   * because the agent reads every message at its next tool call.
   */
  delivery?: "prompt" | "on_read";
  /** The backend took the message, so the run is read again. */
  onSent: () => void;
}

/**
 * RSG-FR-CHUQ / RSG-FR-ZRVF / RSG-FR-SMOD / RSG-FR-PLXY: the field and its
 * two buttons. Keyed by the run at its host, so the text stays while the
 * region re-renders after an event.
 */
export function SteerComposer({ runId, onSent, delivery = "prompt" }: SteerComposerProps) {
  const onRead = delivery === "on_read";
  const [text, setText] = useState("");
  const [sending, setSending] = useState(false);
  const [refusal, setRefusal] = useState<string | null>(null);
  const refusalId = useId();
  const fieldRef = useRef<HTMLTextAreaElement>(null);
  // The field gets focus again after a send that took focus away.
  const refocus = useRef(false);
  const mac = isMacPlatform();
  const ready = steeringSendable(text) && !sending;
  const rows = Math.min(MAX_ROWS, Math.max(MIN_ROWS, text.split("\n").length));

  useEffect(() => {
    if (sending || !refocus.current) return;
    refocus.current = false;
    // A Send button that the send disabled holds focus, or the browser
    // dropped it to the body. Focus that the author moved elsewhere stays.
    const active = document.activeElement;
    const onDisabled = active instanceof HTMLButtonElement && active.disabled;
    if (focusIsDropped() || onDisabled) fieldRef.current?.focus();
  }, [sending]);

  const send = (mode: SteeringMode) => {
    if (!ready) return;
    refocus.current = true;
    setSending(true);
    setRefusal(null);
    logInfo(["frontend"], "graduation steering sent", {
      runId,
      mode,
      length: steeringLength(text),
    });
    api
      .steerGraduationTurn(runId, text, mode)
      .then((entry) => {
        logInfo(["frontend"], "graduation steering recorded", {
          runId,
          steeringId: entry.id,
          mode,
          state: entry.state,
        });
        setText("");
        onSent();
      })
      .catch((error: unknown) => {
        // RSG-FR-PLXY: the text stays, and the refusal reads in words.
        logWarn(["frontend"], "graduation steering refused", {
          runId,
          mode,
          code: codeOf(error),
        });
        setRefusal(steeringRefusalWords(String(error)));
      })
      .finally(() => setSending(false));
  };

  // RSG-FR-ZRVF: Ctrl+Enter (Cmd+Enter on macOS) is Send now, and with Shift
  // it is Send after current step.
  const onKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.key !== "Enter") return;
    const command = mac ? event.metaKey : event.ctrlKey;
    if (!command || event.altKey) return;
    event.preventDefault();
    // RSG-FR-MOJT: one mode where the agent reads the messages.
    send(onRead || event.shiftKey ? "after_step" : "interrupt");
  };

  const length = steeringLength(text);
  const over = length > STEERING_TEXT_LIMIT;
  const nowKeys = mac ? "⌘⏎" : "Ctrl+Enter";
  const laterKeys = mac ? "⇧⌘⏎" : "Shift+Ctrl+Enter";
  return (
    <div className="graduation__composer" data-testid="graduation-steer-composer">
      <textarea
        ref={fieldRef}
        className="textarea graduation__composer-field"
        aria-label="Message to the agent"
        aria-describedby={refusal ? refusalId : undefined}
        aria-invalid={over || undefined}
        placeholder={STEER_PLACEHOLDER}
        rows={rows}
        value={text}
        onChange={(event) => setText(event.target.value)}
        onKeyDown={onKeyDown}
        data-testid="graduation-steer-field"
      />
      {refusal ? (
        <p
          id={refusalId}
          className="graduation__composer-refusal t-meta"
          role="alert"
          data-testid="graduation-steer-refusal"
        >
          {refusal}
        </p>
      ) : null}
      <div className="graduation__composer-actions">
        {steeringCounterShows(text) ? (
          <span
            className="graduation__composer-counter t-meta"
            data-over={over || undefined}
            aria-live="polite"
            data-testid="graduation-steer-counter"
          >
            {length} / {STEERING_TEXT_LIMIT}
          </span>
        ) : null}
        {onRead ? (
          <button
            type="button"
            className="btn btn--sm btn--primary"
            disabled={!ready}
            aria-keyshortcuts={mac ? "Meta+Enter" : "Control+Enter"}
            title={nowKeys}
            onClick={() => send("after_step")}
          >
            Send
            <kbd className="graduation__composer-keys" aria-hidden="true">
              {nowKeys}
            </kbd>
          </button>
        ) : (
          <>
            <button
              type="button"
              className="btn btn--sm btn--default"
              disabled={!ready}
              aria-keyshortcuts={mac ? "Shift+Meta+Enter" : "Shift+Control+Enter"}
              title={laterKeys}
              onClick={() => send("after_step")}
            >
              Send after current step
            </button>
            <button
              type="button"
              className="btn btn--sm btn--primary"
              disabled={!ready}
              aria-keyshortcuts={mac ? "Meta+Enter" : "Control+Enter"}
              title={nowKeys}
              onClick={() => send("interrupt")}
            >
              Send now
              <kbd className="graduation__composer-keys" aria-hidden="true">
                {nowKeys}
              </kbd>
            </button>
          </>
        )}
      </div>
      {onRead ? (
        <p className="graduation__composer-hint t-meta" data-testid="graduation-steer-on-read">
          {ON_READ_HINT}
        </p>
      ) : null}
    </div>
  );
}

/** RSG-FR-MOJT: what a message to a CLI turn waits for. */
export const ON_READ_HINT = "The agent reads the message at its next tool call.";

/** RSG-FR-XAEI: the muted line a live CLI turn shows in the composer's place. */
export function CliSteeringLine() {
  return (
    <p className="graduation__steering-unavailable t-meta" data-testid="graduation-steering-cli">
      {STEERING_NEEDS_PROTOCOL}
    </p>
  );
}

interface PendingRowProps {
  runId: string;
  entry: SteeringEntry;
  onWithdrawn: () => void;
  /** The row goes away, so focus goes to the next row or to the composer. */
  onLeave?: (steeringId: string) => void;
}

/** RSG-FR-FWUN: one queued entry and its Withdraw action. */
function PendingRow({ runId, entry, onWithdrawn, onLeave }: PendingRowProps) {
  const agentName = useDefaultAgentName();
  const [busy, setBusy] = useState(false);
  const [refusal, setRefusal] = useState<string | null>(null);
  const button = useRef<HTMLButtonElement>(null);
  // The Withdraw button gets focus again after a refusal enables it.
  const refocus = useRef(false);
  // Focus was in the row when it was last seen. A row that the reload
  // removes while it holds focus gives focus to the next row.
  const holdsFocus = useRef(false);
  const leave = useRef(onLeave);
  leave.current = onLeave;
  const line = firstLine(entry.text);

  useEffect(() => {
    if (busy || !refocus.current) return;
    refocus.current = false;
    // Focus that the author moved to another control stays there.
    if (!focusIsDropped() && document.activeElement !== button.current) return;
    button.current?.focus();
  }, [busy]);

  useEffect(
    () => () => {
      if (holdsFocus.current && focusIsDropped()) leave.current?.(entry.id);
    },
    [entry.id],
  );

  const withdraw = () => {
    setBusy(true);
    setRefusal(null);
    refocus.current = false;
    logInfo(["frontend"], "graduation steering withdrawal sent", {
      runId,
      steeringId: entry.id,
    });
    api
      .withdrawGraduationSteering(runId, entry.id)
      .then(() => {
        // Focus moves before the reload removes the row.
        holdsFocus.current = false;
        onLeave?.(entry.id);
        onWithdrawn();
      })
      .catch((error: unknown) => {
        logWarn(["frontend"], "graduation steering withdrawal refused", {
          runId,
          steeringId: entry.id,
          code: codeOf(error),
        });
        refocus.current = true;
        setRefusal(steeringRefusalWords(String(error)));
        onWithdrawn();
      })
      .finally(() => setBusy(false));
  };

  return (
    <li
      className="graduation__pending-row"
      data-steering-id={entry.id}
      data-testid="graduation-steering-pending"
      onFocus={() => (holdsFocus.current = true)}
      onBlur={() => (holdsFocus.current = false)}
    >
      <span className="graduation__pending-mode t-meta">
        {pendingModeWords(entry.mode)}
        {entry.by === "maintainer" && ` from ${agentName}`}
      </span>
      <span className="graduation__pending-text" title={entry.text}>
        “{line}”
      </span>
      <button
        ref={button}
        type="button"
        className="btn btn--sm btn--ghost graduation__pending-withdraw"
        aria-label={`Withdraw “${line}”`}
        disabled={busy}
        onClick={withdraw}
      >
        Withdraw
      </button>
      {refusal ? (
        <p className="graduation__pending-refusal t-meta" role="alert">
          {refusal}
        </p>
      ) : null}
    </li>
  );
}

interface PendingRowsProps {
  runId: string;
  entries: SteeringEntry[];
  onWithdrawn: () => void;
  onLeave?: (steeringId: string) => void;
}

/** RSG-FR-FWUN: the queued entries, in the order they were submitted. */
export function PendingSteeringRows({ runId, entries, onWithdrawn, onLeave }: PendingRowsProps) {
  if (entries.length === 0) return null;
  return (
    <ul className="graduation__pending" aria-label="Queued messages">
      {entries.map((entry) => (
        <PendingRow
          key={entry.id}
          runId={runId}
          entry={entry}
          onWithdrawn={onWithdrawn}
          onLeave={onLeave}
        />
      ))}
    </ul>
  );
}

/**
 * RSG-FR-ERBM: every entry the author gave the run, collapsed by default. A
 * `<details>` keeps its open state while the region re-renders.
 */
export function AuthorSteering({ entries }: { entries: SteeringEntry[] }) {
  const agentName = useDefaultAgentName();
  if (entries.length === 0) return null;
  return (
    <details className="graduation__author-steering" data-testid="graduation-author-steering">
      <summary className="graduation__author-steering-summary">
        Author steering · {entries.length}
      </summary>
      <ol className="graduation__author-steering-list">
        {entries.map((entry) => (
          <li
            key={entry.id}
            className="graduation__author-steering-entry"
            data-state={entry.state}
            data-testid="graduation-author-steering-entry"
          >
            <p className="graduation__author-steering-meta t-meta">
              <time dateTime={entry.submittedAt}>{clockOf(entry.submittedAt)}</time>
              {entry.by === "maintainer" && <span>from {agentName}</span>}
              <span>{steeringModeWords(entry.mode)}</span>
              <span className="graduation__author-steering-state">
                {steeringStateWords(entry.state)}
              </span>
              <span>{steeringTurnWords(entry)}</span>
            </p>
            <p className="graduation__author-steering-text">{entry.text}</p>
          </li>
        ))}
      </ol>
    </details>
  );
}
