/**
 * The passes of the selected phase, and the steps of the selected pass
 * (`../../../specifications/ui/GLW-graduation-log-window.md` GLW-FR-CKLZ,
 * GLW-FR-DDXJ, GLW-FR-QNHH, GLW-FR-SIFJ).
 */

import { useCallback, useMemo, useRef } from "react";

import {
  BEFORE_FIRST_STEP,
  durationLabel,
  findingsWord,
  passViews,
  shortDurationLabel,
  stepKey,
  stepTook,
  stepWords,
} from "../../state/graduation";
import { passPhaseFacts, type LogScopeEntry } from "../../state/graduation/logScopes";
import { useNow } from "../../hooks/useNow";
import type { GraduationLogOutline, GraduationLogStep, GraduationRun } from "../../types";

/** GLW-FR-YFXO, GLW-FR-SIFJ: how long a step was active, up to now. */
export function StepTime({ step, short }: { step: GraduationLogStep; short?: boolean }) {
  const nowMs = useNow(Boolean(step.activeSince));
  const since = Date.parse(step.activeSince ?? "");
  const ms = step.durationMs + (Number.isNaN(since) ? 0 : Math.max(0, nowMs - since));
  // A step that was never active has no time, and a skipped one shows none.
  if (step.status === "skipped" || (ms === 0 && !step.activeSince)) return null;
  return <>{short ? shortDurationLabel(ms) : durationLabel(ms)}</>;
}

function PassTime({ run, phaseId, pass }: { run: GraduationRun; phaseId: string; pass: number }) {
  const { live } = passPhaseFacts(run, phaseId, pass, 0);
  const nowMs = useNow(live);
  const { spentMs } = passPhaseFacts(run, phaseId, pass, nowMs);
  return spentMs === null ? null : <>{shortDurationLabel(spentMs)}</>;
}

/** The time of a pass that is over. One that goes on would change each second. */
function spentWords(run: GraduationRun, phaseId: string, pass: number | null): string {
  if (pass === null) return "";
  const { live, spentMs } = passPhaseFacts(run, phaseId, pass, 0);
  return live || spentMs === null ? "" : shortDurationLabel(spentMs);
}

export interface PassListProps {
  run: GraduationRun;
  phaseId: string;
  entries: LogScopeEntry[];
  selectedKey: string | null;
  onSelect: (key: string) => void;
  outline: GraduationLogOutline | null;
  /** Whether a turn of the selected entry goes on. */
  live: boolean;
  onOpenStep: (key: string) => void;
}

export function PassList(props: PassListProps) {
  const { run, phaseId, entries, selectedKey, onSelect, outline, live, onOpenStep } = props;
  const list = useRef<HTMLElement | null>(null);
  const views = useMemo(() => passViews(run), [run]);

  /** GLW-FR-CKLZ: what a pass came to, in a few words. */
  const noteOf = (pass: number | null): string => {
    if (pass === null) return "";
    if (passPhaseFacts(run, phaseId, pass, 0).live) return "working";
    const raised = views.find((view) => view.pass === pass)?.raised.length ?? 0;
    return raised > 0 ? findingsWord(raised) : "";
  };

  // GLW-FR-QNHH: moving between the entries of the pass list with the keyboard
  // selects the entry, and the viewport re-reads the newly selected scope.
  const onKeyDown = useCallback(
    (event: React.KeyboardEvent<HTMLElement>) => {
      if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
      // The entry the reader is standing on is the one the move starts from,
      // which is the focused one where there is one and the selected one
      // otherwise.
      const focused = (document.activeElement as HTMLElement | null)?.dataset?.entry;
      const at = entries.findIndex((entry) => entry.key === (focused ?? selectedKey));
      const next = event.key === "ArrowDown" ? at + 1 : at - 1;
      if (at < 0 || next < 0 || next >= entries.length) return;
      event.preventDefault();
      onSelect(entries[next].key);
      list.current?.querySelector<HTMLElement>(`[data-entry="${entries[next].key}"]`)?.focus();
    },
    [entries, onSelect, selectedKey],
  );

  return (
    <nav
      className="glw__passes"
      ref={list}
      aria-label="Passes and steps"
      onKeyDown={onKeyDown}
      data-testid="glw-pass-list"
    >
      <p className="t-eyebrow glw__passes-head">Passes</p>
      {entries.length === 0 && (
        <p className="t-meta" data-testid="glw-no-passes">
          This phase recorded no pass.
        </p>
      )}
      {entries.map((entry) => {
        const selected = entry.key === selectedKey;
        return (
          <div key={entry.key}>
            <button
              type="button"
              data-entry={entry.key}
              data-selected={selected ? "true" : undefined}
              className="glw__pass"
              aria-current={selected ? "true" : undefined}
              // GLW-FR-DDXJ: the run-level entry is labelled as run-level and
              // is never named as a pass or numbered as one.
              aria-label={
                entry.kind === "run_level"
                  ? "Run-level agent activity of this phase"
                  : [entry.label, noteOf(entry.pass), spentWords(run, phaseId, entry.pass)]
                      .filter(Boolean)
                      .join(", ")
              }
              onClick={() => onSelect(entry.key)}
            >
              <span className="glw__pass-name">{entry.label}</span>
              <span className="glw__pass-note">{noteOf(entry.pass)}</span>
              {entry.pass !== null && (
                <span className="t-meta">
                  <PassTime run={run} phaseId={phaseId} pass={entry.pass} />
                </span>
              )}
            </button>
            {selected && outline && outline.steps.length > 0 && (
              <ul className="glw__steps" aria-label={`Steps of ${entry.label}`}>
                {outline.steps.map((step) => (
                  <StepEntry
                    key={stepKey(step.title)}
                    step={step}
                    live={live}
                    onOpen={() => onOpenStep(stepKey(step.title))}
                  />
                ))}
              </ul>
            )}
          </div>
        );
      })}
    </nav>
  );
}

/** GLW-FR-SIFJ: the mark of a step. Its state is in words beside it. */
function markOf(step: GraduationLogStep, live: boolean): string {
  if (step.status === "in_progress" && live) return "dot dot--live";
  return step.status === "done" ? "dot dot--active" : "dot glw__step-ring";
}

function StepEntry({
  step,
  live,
  onOpen,
}: {
  step: GraduationLogStep;
  live: boolean;
  onOpen: () => void;
}) {
  const title = step.title ?? BEFORE_FIRST_STEP;
  const words = stepWords(step, live);
  const took = stepTook(step);
  return (
    <li>
      <button
        type="button"
        className="glw__step"
        data-status={step.status}
        // GLW-FR-YFXO: a step that holds no row has nothing to open.
        disabled={typeof step.firstSequence !== "number"}
        aria-label={[title, words, took === null ? "" : shortDurationLabel(took)]
          .filter(Boolean)
          .join(", ")}
        onClick={onOpen}
      >
        <span className={markOf(step, live)} aria-hidden="true" />
        <span>{title}</span>
        <span className="t-meta">
          <StepTime step={step} short />
        </span>
      </button>
    </li>
  );
}
