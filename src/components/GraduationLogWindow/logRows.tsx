/**
 * The rows of a run's log: messages, calls, events, and protocol events
 * (`../../../specifications/ui/GLW-graduation-log-window.md` GLW-FR-KHGP,
 * GLW-FR-XSRH, GLW-FR-VSYG, GLW-FR-TWLF, GLW-FR-BZBG).
 *
 * The log window and the live output of the Factory run tab show the same rows,
 * so nothing here knows which of them it stands in.
 */

import { memo, useCallback, useId, useMemo, useState } from "react";

import {
  durationLabel,
  millisBetween,
  outcomeWords,
  showsLines,
} from "../../state/graduation";
import { useNow } from "../../hooks/useNow";
import type { GraduationLogRow, GraduationLogRowCall } from "../../types";
import { kindLabel } from "../AgentActivityLine";
import { Icon } from "../icons";
import { CallDetail, type RowScope } from "./callDetail";
import { SubagentRows } from "./subagentRows";

/** GLW-FR-XSRH: the local time as hours and minutes. */
export function shortClockOf(at: string): string {
  const when = new Date(at);
  if (Number.isNaN(when.getTime())) return "";
  // `h23` keeps the time in its narrow column in each locale.
  return when.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit", hourCycle: "h23" });
}

/** GLW-FR-EUHL: the whole local time. The two times of a row have one form. */
export function longClockOf(at: string): string {
  const when = new Date(at);
  if (Number.isNaN(when.getTime())) return "";
  return when.toLocaleTimeString(undefined, {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
    hourCycle: "h23",
  });
}

/** GLW-FR-VIUD: which calls the author opened, by the sequence of their row. */
export interface OpenCalls {
  opened: ReadonlySet<number>;
  toggle: (sequence: number) => void;
  /** Close them all, for another scope. */
  reset: () => void;
}

export interface LogRowProps {
  row: GraduationLogRow;
  scope: RowScope;
  open: OpenCalls;
  /** GLW-FR-SGIN: the row stands on its own, away from the call it belongs to. */
  alone?: boolean;
  protocol?: boolean;
  /** Told when an open row drew what it read, which changes its height. */
  onDrawn?: () => void;
}

/** GLW-FR-QUOL: the time of a call that runs, which advances without a read. */
function Elapsed({ since }: { since: string }) {
  const nowMs = useNow(true);
  return <>{durationLabel(nowMs - Date.parse(since))}</>;
}

function Took({ row, call }: { row: GraduationLogRow; call: GraduationLogRowCall }) {
  if (call.outcome === "running") return <Elapsed since={row.at} />;
  const ms = call.endedAt ? millisBetween(row.at, call.endedAt) : null;
  return ms === null ? null : <>{durationLabel(ms)}</>;
}

/** GLW-FR-TWLF: the outcome in words, or the lines of an edit. */
function Outcome({ call }: { call: GraduationLogRowCall }) {
  if (showsLines(call)) {
    return (
      <span className="glw-call__outcome" data-outcome="ok">
        <span className="glw-call__added">+{call.added}</span>
        <span className="glw-call__removed">−{call.removed}</span>
      </span>
    );
  }
  return (
    <span className="glw-call__outcome" data-outcome={call.outcome}>
      {call.outcome === "running" && <span className="dot dot--live" aria-hidden="true" />}
      {outcomeWords(call)}
    </span>
  );
}

/**
 * GLW-FR-VSYG: the name of a call's row, with its parts apart. A time that
 * advances is no part of it, or a screen reader would hear it change.
 */
function callName(row: GraduationLogRow, call: GraduationLogRowCall): string {
  const outcome = showsLines(call)
    ? `${linesWord(call.added)} added, ${linesWord(call.removed)} removed`
    : outcomeWords(call);
  const ms = call.endedAt ? millisBetween(row.at, call.endedAt) : null;
  const children = call.childCount > 0 ? entriesWord(call.childCount) : null;
  return [call.tool, call.title, call.target, children, outcome, ms === null ? null : durationLabel(ms)]
    .filter(Boolean)
    .join(", ");
}

const linesWord = (count: number | null | undefined) => (count === 1 ? "1 line" : `${count} lines`);

const entriesWord = (count: number) => (count === 1 ? "1 entry" : `${count} entries`);

function CallRow({ row, call, scope, open, protocol, onDrawn }: LogRowProps & { call: GraduationLogRowCall }) {
  const panel = useId();
  const expanded = open.opened.has(row.sequence);
  return (
    <div className="glw-call">
      <button
        type="button"
        className="glw-call__line"
        aria-label={callName(row, call)}
        aria-expanded={expanded}
        aria-controls={expanded ? panel : undefined}
        title={longClockOf(row.at)}
        onClick={() => open.toggle(row.sequence)}
      >
        <Icon.CaretRight size={12} className="glw-chevron" aria-hidden="true" />
        <span className="t-meta glw-call__tool">{call.tool}</span>
        <span className="glw-call__what">
          {call.title && <span className="glw-call__title">{call.title}</span>}
          {call.target && <span className="glw-call__target">{call.target}</span>}
          {call.childCount > 0 && (
            <span className="t-meta glw-call__children">
              {entriesWord(call.childCount)}
            </span>
          )}
        </span>
        <Outcome call={call} />
        <span className="t-meta glw-call__took">
          <Took row={row} call={call} />
        </span>
      </button>
      {expanded && (
        <div id={panel} className="glw-call__body">
          <CallDetail scope={scope} row={row} onDrawn={onDrawn} />
          {call.childCount > 0 && (
            <SubagentRows
              scope={scope}
              parent={row}
              protocol={protocol ?? false}
              onDrawn={onDrawn}
              render={(child) => (
                <LogRow
                  key={child.sequence}
                  row={child}
                  scope={scope}
                  open={open}
                  protocol={protocol}
                  onDrawn={onDrawn}
                />
              )}
            />
          )}
        </div>
      )}
    </div>
  );
}

/** GLW-FR-KHGP: one row. */
export const LogRow = memo(function LogRow(props: LogRowProps) {
  const { row, alone } = props;
  return (
    <div
      className="glw-row"
      data-testid="glw-row"
      data-type={row.type}
      data-sequence={row.sequence}
      data-anchor={`row-${row.sequence}`}
    >
      {alone && row.parent && (
        <p className="t-meta glw-row__parent">in {row.parent.label}</p>
      )}
      {row.call ? (
        <CallRow {...props} call={row.call} />
      ) : row.type === "message" ? (
        <div className="glw-message">
          <span className="t-meta" title={longClockOf(row.at)}>
            {shortClockOf(row.at)}
          </span>
          <p className="glw-message__text">{row.text}</p>
        </div>
      ) : row.type === "protocol" ? (
        <div className="t-meta glw-protocol">
          <span>{longClockOf(row.at)}</span>
          <span className="glw-protocol__text">{row.text}</span>
        </div>
      ) : (
        <div className="glw-event" data-kind={row.kind}>
          <span className="t-meta" title={longClockOf(row.at)}>
            {shortClockOf(row.at)}
          </span>
          <span className="glw-event__kind">{kindLabel(row.kind)}</span>
          <span className="glw-event__text">{row.text}</span>
        </div>
      )}
    </div>
  );
});

/** The open calls of one log. The value changes only when one opens or closes. */
export function useOpenCalls(onToggle?: (sequence: number) => void): OpenCalls {
  const [opened, setOpened] = useState<ReadonlySet<number>>(() => new Set());
  const toggle = useCallback(
    (sequence: number) => {
      onToggle?.(sequence);
      setOpened((held) => {
        const next = new Set(held);
        if (!next.delete(sequence)) next.add(sequence);
        return next;
      });
    },
    [onToggle],
  );
  const reset = useCallback(
    () => setOpened((held) => (held.size === 0 ? held : new Set())),
    [],
  );
  return useMemo(() => ({ opened, toggle, reset }), [opened, toggle, reset]);
}

const NONE_OPEN: ReadonlySet<number> = new Set();

export function LogRows({
  rows,
  open,
  ...rest
}: { rows: readonly GraduationLogRow[] } & Omit<LogRowProps, "row">) {
  // A row that is closed is told of no other, so opening one call draws one row
  // again and not thousands.
  const { toggle, reset } = open;
  const closed = useMemo(() => ({ opened: NONE_OPEN, toggle, reset }), [toggle, reset]);
  return (
    <>
      {rows.map((row) => (
        <LogRow key={row.sequence} row={row} open={open.opened.has(row.sequence) ? open : closed} {...rest} />
      ))}
    </>
  );
}
