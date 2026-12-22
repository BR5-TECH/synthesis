/**
 * The graduation log window
 * (`../../../specifications/ui/GLW-graduation-log-window.md`).
 *
 * A modal overlay opened from one phase of one run (GLW-FR-ALZI). It is bound
 * to that run and that phase and to no other: it holds no run selector, changes
 * no run state, and every operation it invokes is a read (GLW-FR-BLWH,
 * GLW-FR-OPQQ, GLW-FR-FPUX).
 *
 * It knows no stage id, no stage label, and no stage count (GLW-FR-MZUP): the
 * phase is the descriptor the opener passed it.
 */

import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import {
  durationLabel,
  groupRows,
  holdsRows,
  openingStep,
  runTitle,
  stepKey,
  stepTook,
  stepWords,
  type LogGroup,
} from "../../state/graduation";
import { openingEntry, passPhaseFacts, scopeEntries, scopeOf } from "../../state/graduation/logScopes";
import type { ProgressStage } from "../../state/runProgress";
import type { GraduationLogRowFilter, GraduationLogSpan, GraduationRun } from "../../types";
import { useModalFocus } from "../../hooks/useModalFocus";
import { Icon } from "../icons";
import type { RowScope } from "./callDetail";
import { WindowControls, WindowHead } from "./head";
import { LogRows, useOpenCalls } from "./logRows";
import { PassList, StepTime } from "./passList";
import { TimeStrip } from "./timeStrip";
import { useLogOutline } from "./useLogOutline";
import { useLogScope } from "./useLogScope";
import { useViewport, type ReaderPlace } from "./useViewport";
import { ViewportState } from "./viewport";

/** How long the window waits before a typed query is sent. */
export const SEARCH_DEBOUNCE_MS = 200;

export interface GraduationLogWindowProps {
  /** GLW-FR-BLWH: the run whose stage the author activated, and no other. */
  run: GraduationRun;
  /** GLW-FR-BWOS: the stage descriptor the opener passed. It is not changed here. */
  stage: ProgressStage;
  /** GLW-FR-ELJO: the pass that the opener names, or null for the newest one. */
  pass?: number | null;
  onClose: () => void;
  /** GLW-FR-OOYK: where focus returns when the window closes. */
  returnFocus?: HTMLElement | null;
}

const NO_STEPS: ReadonlyMap<string, boolean> = new Map();

export function GraduationLogWindow({
  run,
  stage,
  pass = null,
  onClose,
  returnFocus,
}: GraduationLogWindowProps) {
  const entries = useMemo(() => scopeEntries(run, stage.id), [run, stage.id]);

  // GLW-FR-XZQM: the opening selection is settled once, from the activity
  // index the run record already carries, and no later growth of it moves it.
  const [selectedKey, setSelectedKey] = useState<string | null>(
    () => openingEntry(run, stage.id, pass)?.key ?? null,
  );
  const selected = entries.find((entry) => entry.key === selectedKey) ?? entries[0] ?? null;
  const entryKey = selected?.key ?? null;

  const [queryInput, setQueryInput] = useState("");
  const [query, setQuery] = useState("");
  // GLW-FR-KEXN: where the reader stood in the whole log, while it is narrowed.
  const left = useRef<ReaderPlace | null>(null);
  const leaveWholeLog = useRef<() => void>(() => {});
  useEffect(() => {
    const timer = setTimeout(() => {
      if (queryInput.trim() !== "") leaveWholeLog.current();
      setQuery(queryInput);
    }, SEARCH_DEBOUNCE_MS);
    return () => clearTimeout(timer);
  }, [queryInput]);
  const [filter, setFilter] = useState<GraduationLogRowFilter>("all");
  const [protocol, setProtocol] = useState(false);
  const searching = query.trim() !== "";
  const narrowed = searching || filter !== "all";

  const { state, ready, loadOlder, reach, reload } = useLogScope({
    runId: run.id,
    phaseId: stage.id,
    entry: selected,
    query,
    filter,
    protocol,
    runState: run.state,
  });
  const outline = useLogOutline(run.id, stage.id, selected, run.state);
  // The backend knows whether a turn of the scope goes on. Until it answers, the
  // stage history of the run says so.
  const live =
    outline?.live ??
    (typeof selected?.pass === "number" && passPhaseFacts(run, stage.id, selected.pass, 0).live);

  // GLW-FR-NBJD: what the author opened or closed stays. Beside it, one step
  // is open by itself, and it changes only while follow is on.
  const [stepsSet, setStepsSet] = useState(NO_STEPS);
  const [autoStep, setAutoStep] = useState<string | null>(null);
  const viewportScope = [run.id, stage.id, entryKey, filter, query].join(" ");
  // What a control opens is a reason to hold the viewport where it is.
  const holdRef = useRef<(key: string) => void>(() => {});
  const calls = useOpenCalls(useCallback((sequence: number) => holdRef.current(`row-${sequence}`), []));
  // What a row reads for itself changes its height after the rows are drawn.
  const [drawn, setDrawn] = useState(0);
  const onDrawn = useCallback(() => setDrawn((count) => count + 1), []);
  const view = useViewport({
    scope: viewportScope,
    content: [state.rows, state.loadingOlder, outline, stepsSet, autoStep, calls.opened, drawn],
    onNearStart: loadOlder,
  });
  const { following, bring, putBack, hold } = view;
  holdRef.current = hold;
  leaveWholeLog.current = () => {
    if (!narrowed) left.current ??= view.place();
  };
  const { reset: resetCalls } = calls;
  useEffect(() => {
    setStepsSet(NO_STEPS);
    setAutoStep(null);
    resetCalls();
    left.current = null;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [run.id, stage.id, entryKey]);
  const opening = openingStep(outline);
  useEffect(() => {
    setAutoStep((held) => (following || held === null ? opening : held));
  }, [following, opening]);

  const overlay = useRef<HTMLDivElement | null>(null);
  // GLW-FR-ONEV / GLW-FR-OOYK: focus moves into the overlay and stays there,
  // Escape closes it, and closing returns focus to the phase that opened it.
  // The hook reads `onClose` through a ref, so Escape calls the current one.
  useModalFocus(overlay, onClose, { returnFocus });

  const groups = useMemo(() => {
    const all = groupRows(state.rows, outline);
    // GLW-FR-SGIN: a narrowed log shows the groups that hold a match.
    return narrowed ? (all?.filter((group) => group.rows.length > 0) ?? null) : all;
  }, [state.rows, outline, narrowed]);

  const isOpen = (key: string) => narrowed || (stepsSet.get(key) ?? key === (autoStep ?? opening));
  const openStep = useCallback(
    (key: string) => {
      setStepsSet((held) => new Map(held).set(key, true));
      // GLW-FR-ALGO: its rows can stand on a page that is not held yet.
      const first = outline?.steps.find((step) => stepKey(step.title) === key)?.firstSequence;
      if (typeof first === "number") reach(first);
    },
    [outline, reach],
  );
  /** A place of the whole log is shown in the whole log. */
  const showAll = useCallback(() => {
    left.current = null;
    setFilter("all");
    setQueryInput("");
    setQuery("");
  }, []);

  // A narrowed log is read anew before it holds the place, and a change of
  // scope clears what the viewport waits for. So the place is kept here.
  const [asked, setAsked] = useState<{ anchor: string; step: string; sequence: number | null } | null>(null);
  useEffect(() => {
    if (!asked || narrowed || !ready) return;
    setAsked(null);
    openStep(asked.step);
    if (asked.sequence !== null) reach(asked.sequence);
    bring(asked.anchor);
  }, [asked, narrowed, ready, openStep, reach, bring]);
  // GLW-FR-KEXN: the whole log is back, and so is the reader's place in it.
  useEffect(() => {
    if (narrowed || !ready || !left.current) return;
    const back = left.current;
    left.current = null;
    const row = /^row-(\d+)$/.exec(back.at?.key ?? "");
    if (row && !back.following) reach(Number(row[1]));
    putBack(back);
  }, [narrowed, ready, reach, putBack]);
  const goToStep = (key: string) => {
    showAll();
    setAsked({ anchor: `step-${key}`, step: key, sequence: null });
  };
  const goToCall = (span: GraduationLogSpan) => {
    showAll();
    setAsked({ anchor: `row-${span.sequence}`, step: stepKey(span.step), sequence: span.sequence });
  };

  const scope = useMemo<RowScope>(
    () => ({
      runId: run.id,
      phaseId: stage.id,
      pass: selected ? scopeOf(selected) : { kind: "phase" },
    }),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [run.id, stage.id, entryKey],
  );
  const rowProps = { scope, open: calls, alone: narrowed, protocol, onDrawn };
  const entryLabel =
    selected?.kind === "run_level" ? "The run-level entry" : (selected?.label ?? "This phase");
  const stateView = ViewportState({
    entryLabel,
    query,
    narrowed: filter !== "all",
    state,
    onRetry: reload,
  });
  const protocolEvents = outline?.protocolCount ?? 0;
  // GLW-FR-UAXV: they stand in the whole log alone.
  const protocolShown = protocol && filter === "all";
  // A press that began inside the window is no press on what is around it.
  const pressedScrim = useRef(false);

  return (
    <div
      className="scrim"
      onMouseDown={(event) => {
        pressedScrim.current = event.target === event.currentTarget;
      }}
      onClick={(event) => {
        if (pressedScrim.current && event.target === event.currentTarget) onClose();
      }}
    >
      <div
        ref={overlay}
        className="modal glw"
        role="dialog"
        aria-modal="true"
        // GLW-FR-OMZA: the run and the phase in the visible head and in the
        // accessible name, so a reader who opened it from one of several runs
        // is told which one they are in.
        aria-label={`Agent activity of ${runTitle(run)}, phase ${stage.label}`}
        data-testid="graduation-log-window"
        data-run={run.id}
        data-phase={stage.id}
      >
        <WindowHead run={run} stage={stage} entry={selected} live={live} onClose={onClose} />
        <WindowControls
          query={queryInput}
          onQuery={setQueryInput}
          matches={searching ? state.matchedTotal : null}
          filter={filter}
          onFilter={(next) => {
            if (next !== "all") leaveWholeLog.current();
            setFilter(next);
          }}
        />

        <div className="glw__body">
          <PassList
            run={run}
            phaseId={stage.id}
            entries={entries}
            selectedKey={entryKey}
            onSelect={setSelectedKey}
            outline={outline}
            live={live}
            onOpenStep={goToStep}
          />
          <div className="glw__log">
            <TimeStrip outline={outline} live={live} onOpenCall={goToCall} />
            <div
              className="glw__viewport"
              ref={view.ref}
              onScroll={view.onScroll}
              tabIndex={0}
              role="region"
              // GLW-FR-OMZA / GLW-FR-DDXJ: the region names the phase and the
              // selected entry, in words.
              aria-label={`${stage.label} agent activity, ${selected?.label ?? "no entry"}`}
              data-testid="glw-viewport"
              data-following={following ? "true" : "false"}
            >
              {/* GLW-FR-UZAB: loading an older page is its own indication and
                  is none of the five states — what is held stays readable. */}
              {state.loadingOlder && (
                <p className="t-meta glw__older" data-testid="glw-loading-older">
                  Reading older output…
                </p>
              )}
              {/* GLW-FR-QDWA: once a page reports that it holds the oldest row,
                  the window states that the beginning is on screen rather than
                  leaving the reader to wonder. */}
              {state.oldestReached && state.rows.length > 0 && !state.loadingOlder && (
                <p className="t-meta glw__older" data-testid="glw-oldest-reached">
                  The beginning of this log is on screen.
                </p>
              )}
              {state.olderFailed && (
                <p className="t-meta glw__older" data-testid="glw-older-failed">
                  The older output could not be read.{" "}
                  <button type="button" className="btn btn--ghost btn--sm" onClick={loadOlder}>
                    Try again
                  </button>
                </p>
              )}
              {stateView ??
                (groups ? (
                  groups.map((group) => (
                    <StepGroup
                      key={group.key}
                      group={group}
                      live={live}
                      open={isOpen(group.key) && holdsRows(group)}
                      fixed={narrowed}
                      partial={
                        !narrowed &&
                        !state.oldestReached &&
                        typeof group.step.firstSequence === "number" &&
                        group.step.firstSequence < state.rows[0].sequence
                      }
                      onToggle={() => {
                        hold(`step-${group.key}`);
                        if (isOpen(group.key)) {
                          setStepsSet((held) => new Map(held).set(group.key, false));
                        } else openStep(group.key);
                      }}
                      onReadEarlier={loadOlder}
                    >
                      <LogRows rows={group.rows} {...rowProps} />
                    </StepGroup>
                  ))
                ) : (
                  <LogRows rows={state.rows} {...rowProps} />
                ))}
            </div>

            <div className="glw__foot">
              {/* GLW-FR-UAXV: the count in words, and the one control. */}
              <span data-testid="glw-protocol-count">
                {protocolEvents === 1 ? "1 protocol event" : `${protocolEvents} protocol events`}{" "}
                {protocolShown ? "shown" : "hidden"}
              </span>
              <button
                type="button"
                className="btn btn--ghost btn--sm"
                aria-pressed={protocolShown}
                aria-label={protocolShown ? "Hide the protocol events" : "Show the protocol events"}
                onClick={() => {
                  // The log is read anew, and the reader keeps their place.
                  leaveWholeLog.current();
                  setProtocol(!protocolShown);
                  if (!protocolShown) setFilter("all");
                }}
                data-testid="glw-protocol"
              >
                {protocolShown ? "Hide" : "Show"}
              </button>
              {/* GLW-FR-KTWX: the labelled control is the only thing that
                  resumes follow, and it states which of its two positions it is
                  in. */}
              <button
                type="button"
                className="btn btn--ghost btn--sm glw__follow"
                aria-pressed={following}
                onClick={view.resume}
                data-testid="glw-follow"
              >
                <span className={following ? "dot dot--active" : "dot dot--draft"} aria-hidden="true" />
                {following ? "Following" : "Resume following"}
              </button>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}

/** GLW-FR-YFXO: the header of one step, and its rows where it is open. */
function StepGroup({
  group,
  live,
  open,
  fixed,
  partial,
  onToggle,
  onReadEarlier,
  children,
}: {
  group: LogGroup;
  live: boolean;
  open: boolean;
  /** GLW-FR-SGIN: a narrowed log holds every group open. */
  fixed: boolean;
  /** GLW-FR-ALGO: the step holds rows on a page that is not read yet. */
  partial: boolean;
  onToggle: () => void;
  onReadEarlier: () => void;
  children: React.ReactNode;
}) {
  const { step } = group;
  const words = stepWords(step, live);
  const took = stepTook(step);
  const count = step.callCount === 1 ? "1 call" : `${step.callCount} calls`;
  const content = (
    <>
      <span className="glw-step__title">{group.title}</span>
      {words && <span className="glw-step__state">{words}</span>}
      <span className="t-meta glw-step__facts">
        {step.callCount > 0 && <span>{count}</span>}
        <span>
          <StepTime step={step} />
        </span>
      </span>
    </>
  );
  return (
    <section
      className="glw-step"
      data-testid="glw-step"
      aria-label={group.title}
    >
      {holdsRows(group) && !fixed ? (
        <button type="button" className="glw-step__head"
          data-anchor={`step-${group.key}`}
          aria-label={[group.title, words, step.callCount > 0 ? count : "", took === null ? "" : durationLabel(took)]
            .filter(Boolean)
            .join(", ")}
          aria-expanded={open}
          onClick={onToggle}
        >
          <Icon.CaretRight size={12} className="glw-chevron" aria-hidden="true" />
          {content}
        </button>
      ) : (
        <div className="glw-step__head glw-step__head--fixed" data-anchor={`step-${group.key}`}>{content}</div>
      )}
      {open && (
        <div className="glw-step__rows">
          {partial && (
            <p className="t-meta glw__older">
              Earlier rows of this step are not read yet.{" "}
              <button type="button" className="btn btn--ghost btn--sm" onClick={onReadEarlier}>
                Read them
              </button>
            </p>
          )}
          {children}
        </div>
      )}
    </section>
  );
}
