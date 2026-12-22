/**
 * The steps of one turn, as the timeline shows them
 * (`../../../specifications/ui/RTL-run-timeline.md` RTL-FR-GJOL through
 * RTL-FR-MMTM).
 *
 * The agent gave every title, so each one is escaped plain text (RTL-FR-BJWX).
 */

import { useState, type ReactNode } from "react";

import {
  activePlace,
  countItems,
  foldedCount,
  itemsSettled,
  minutesLabel,
  revisionMarks,
  stepState,
  stepStateLabel,
  type RevisionMarks,
  type StepPlace,
  type StepState,
  type TurnItem,
  type TurnMilestone,
  type TurnSteps,
} from "../../state/graduation";
import { Icon } from "../icons";
import { IdTags, StepMark } from "./timelineParts";

export interface StepListProps {
  steps: TurnSteps;
  /** RTL-FR-MQEN: whether the turn works. */
  live: boolean;
  nowMs: number;
  /** Names the steps for `revealKey`: the pass they belong to. */
  pass: number;
  /** RTL-FR-EUKG: the revision before, or null for no marks. */
  before?: TurnSteps | null;
  /** RTL-FR-LILR: the step to keep in view, whatever is folded. */
  reveal?: StepPlace | null;
  /** RTL-FR-BEPU: the line that stands under the active step. */
  nowLine?: ReactNode;
  /** RTL-FR-HJEI: the question that waits at one of these steps. */
  question?: StepQuestion | null;
  label: string;
}

/** RTL-FR-HJEI, RTL-FR-NXED: a question, the step it stands at, and its card. */
export interface StepQuestion {
  place: StepPlace;
  card: ReactNode;
  /** RTL-FR-NXED: when it was asked, or null where that is not known. */
  atMs: number | null;
}

/** RTL-FR-HJEI: a question that can stand at no step, but at the phase itself. */
export type TurnQuestion = Omit<StepQuestion, "place"> & { place: StepPlace | null };

/** RTL-FR-LILR: names one step in the document, so a ledger row can find it. */
export function stepKey(pass: number, place: StepPlace): string {
  return `step-${pass}-${place.milestone}-${place.item ?? "m"}`;
}

/** The IDs that the items of a milestone address, once each, in ID order. */
function addressed(milestone: TurnMilestone): string[] {
  const ids = new Set(milestone.items.flatMap((item) => item.addresses));
  // `R2.9` stands before `R2.10`.
  return [...ids].sort((a, b) => a.localeCompare(b, "en", { numeric: true }));
}

function NewMark({ steps }: { steps: TurnSteps }) {
  return <span className="run-tl__new">new in revision {steps.revision}</span>;
}

/** RTL-FR-EUKG: a step that the newest revision dropped. */
function DroppedRow({ title, steps }: { title: string; steps: TurnSteps }) {
  return (
    <li className="run-tl__step" data-state="dropped">
      <span className="run-tl__step-mark" data-state="skipped" aria-hidden="true">
        <Icon.Minus size={14} />
      </span>
      <s className="run-tl__step-title">{title}</s>
      <span className="run-tl__step-meta">dropped in revision {steps.revision}</span>
    </li>
  );
}

/**
 * RTL-FR-UEBR: the word of a state whose mark does not tell it apart. `StepMark`
 * says every state to assistive technology.
 */
function StepWord({ state }: { state: StepState }) {
  if (state === "waiting" || state === "active" || state === "done") return null;
  return (
    <span className="run-tl__step-meta" data-state={state} aria-hidden="true">
      {stepStateLabel(state)}
    </span>
  );
}

function ActiveTime({ sinceMs, nowMs }: { sinceMs: number | null; nowMs: number }) {
  if (sinceMs === null) return null;
  return <span className="run-tl__step-meta">{minutesLabel(sinceMs, nowMs)}</span>;
}

function ItemRow({
  item,
  place,
  marks,
  props,
  active,
}: {
  item: TurnItem;
  place: StepPlace;
  marks: RevisionMarks | null;
  props: StepListProps;
  active: boolean;
}) {
  const { question } = props;
  const asked =
    question?.place.milestone === place.milestone && question.place.item === place.item;
  const state = asked ? "asked" : stepState(item.status, props.live);
  return (
    <li
      className="run-tl__step"
      data-state={state}
      data-reveal={stepKey(props.pass, place)}
      data-testid="run-timeline-item"
    >
      <span className="run-tl__step-row">
        <StepMark state={state} />
        <span className="run-tl__step-title">{item.title}</span>
        <IdTags ids={item.addresses} />
        {marks?.isNew(item.title) && <NewMark steps={props.steps} />}
        {/* RTL-FR-QHCK: how long an active item has been active. */}
        {state === "active" && <ActiveTime sinceMs={item.sinceMs} nowMs={props.nowMs} />}
        <StepWord state={state} />
        {asked && <ActiveTime sinceMs={question.atMs} nowMs={props.nowMs} />}
      </span>
      {active && props.nowLine}
      {asked && question.card}
    </li>
  );
}

export function StepList(props: StepListProps) {
  const { steps, live, nowMs, pass, before, reveal, nowLine, question, label } = props;
  /** RTL-FR-GJOL: the milestones the author opened or folded, by title. */
  const [toggled, setToggled] = useState<ReadonlyMap<string, boolean>>(() => new Map());
  const [expanded, setExpanded] = useState(false);
  // RTL-FR-LILR: a step asked for opens what hides it, once for each request,
  // so the author can fold it again.
  const [shown, setShown] = useState<StepPlace | null>(null);
  if (reveal != null && reveal !== shown) {
    setShown(reveal);
    const asked = steps.milestones[reveal.milestone];
    if (asked) setToggled((held) => new Map(held).set(asked.title, true));
    if (reveal.milestone < foldedCount(steps.milestones)) setExpanded(true);
  }
  const marks = before ? revisionMarks(steps, before) : null;
  const active = live ? activePlace(steps) : null;
  const folded = foldedCount(steps.milestones);
  // RTL-FR-UHIU: "done or skipped" where one folded milestone is skipped.
  const anySkipped = steps.milestones.slice(0, folded).some((m) => m.status === "skipped");
  const foldLabel = `${folded} ${anySkipped ? "done or skipped" : "done"}`;
  return (
    <>
      {folded > 0 && (
        <button
          type="button"
          className="run-tl__fold"
          aria-expanded={expanded}
          data-testid="run-timeline-fold"
          onClick={() => setExpanded(!expanded)}
        >
          {expanded ? <Icon.Caret size={12} /> : <Icon.CaretRight size={12} />}
          {foldLabel}
        </button>
      )}
      <ol className="run-tl__steps" aria-label={label}>
        {steps.milestones.map((milestone, at) => {
          // RTL-FR-WUSB: the milestone that holds the question stays open.
          const holds = question?.place.milestone === at;
          if (at < folded && !expanded && !holds) return null;
          const asked = holds && question.place.item === null;
          const state = asked ? "asked" : stepState(milestone.status, live);
          const items = milestone.items;
          const settled = itemsSettled(milestone);
          const open = holds || (toggled.get(milestone.title) ?? !settled);
          const counts = countItems(milestone);
          const dropped = marks?.dropped.filter((step) => step.milestone === milestone.title) ?? [];
          const here = active?.milestone === at;
          const title = (
            <>
              <StepMark state={state} />
              <span className="run-tl__step-title">{milestone.title}</span>
              <IdTags ids={addressed(milestone)} />
              {marks?.isNew(milestone.title) && <NewMark steps={steps} />}
              {state === "active" && !items.some((item) => item.status === "in_progress") && (
                <ActiveTime sinceMs={milestone.sinceMs} nowMs={nowMs} />
              )}
              <StepWord state={state} />
              {asked && <ActiveTime sinceMs={question.atMs} nowMs={nowMs} />}
              {counts.total > 0 && (
                <span className="run-tl__step-count">
                  {counts.done}/{counts.total}
                  <span className="sr-only"> steps done</span>
                </span>
              )}
            </>
          );
          return (
            <li
              key={`${at}-${milestone.title}`}
              className="run-tl__milestone"
              data-state={state}
              data-reveal={stepKey(pass, { milestone: at, item: null })}
              data-testid="run-timeline-milestone"
            >
              {items.length > 0 ? (
                <button
                  type="button"
                  className="run-tl__step-row run-tl__step-row--control"
                  aria-expanded={open}
                  aria-disabled={holds || undefined}
                  onClick={() => {
                    // A press that shows nothing now must not fold it later.
                    if (!holds) setToggled((held) => new Map(held).set(milestone.title, !open));
                  }}
                >
                  {title}
                </button>
              ) : (
                <span className="run-tl__step-row">{title}</span>
              )}
              {here && active?.item === null && nowLine}
              {asked && question.card}
              {open && (items.length > 0 || dropped.length > 0) && (
                <ol className="run-tl__items">
                  {items.map((item, index) => (
                    <ItemRow
                      key={`${index}-${item.title}`}
                      item={item}
                      place={{ milestone: at, item: index }}
                      marks={marks}
                      props={props}
                      active={here && active?.item === index}
                    />
                  ))}
                  {dropped.map((step) => (
                    <DroppedRow key={`dropped-${step.title}`} title={step.title} steps={steps} />
                  ))}
                </ol>
              )}
            </li>
          );
        })}
        {/* RTL-FR-EUKG: a dropped milestone, and an item whose milestone went. */}
        {(marks?.dropped ?? [])
          .filter(
            (step) =>
              step.milestone === null || !steps.milestones.some((m) => m.title === step.milestone),
          )
          .map((step) => (
            <DroppedRow key={`dropped-${step.title}`} title={step.title} steps={steps} />
          ))}
      </ol>
    </>
  );
}
