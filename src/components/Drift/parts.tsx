/** The parts that the steps of the drift review share (`DRV-drift-review.md`). */
import { useId, useRef, useState, type ReactNode } from "react";

import { editsOf } from "../../state/driftRules";
import { leaveDriftSet, rewriteDifference, type DriftRefusal } from "../../state/driftChecks";
import { useDefaultAgentName } from "../../state/defaultAgentName";
import { loadFactoryPlan } from "../../state/factoryPlan";
import { openFactoryTab, openHldFile, openProjectFile, routeFactoryFromTab } from "../../state/factoryTabs";
import type { DriftAnswer, DriftBehavior, DriftDifference, DriftPart, DriftSide, HldEdit } from "../../types";
import { useFactoryLoad } from "../Factory/useFactoryLoad";
import { Icon } from "../icons";
import { TextDiff } from "../MapPlanProposal/BodyDiff";
import { LEVEL_NAMES, notCheckedIn, notCheckedWords, placeWords, refusalWords } from "./words";

export function Link({ children, onClick, disabled }: { children: ReactNode; onClick: () => void; disabled?: boolean }) {
  return (
    <button type="button" className="drift-link" disabled={disabled} onClick={onClick}>
      {children}
    </button>
  );
}

/** A sentence of the agent. It can hold a name of the code between back quotes. */
export const Sentence = ({ children }: { children: string }) => <>{children.split(/`([^`]+)`/).map((piece, i) => (i % 2 === 1 ? <code key={i}>{piece}</code> : piece))}</>;

/** The head of a row that opens in place: the statement, and a few words under it. */
export function RowHead({ difference, words, isOpen, controls, onToggle }: { difference: DriftDifference; words: string; isOpen: boolean; controls: string; onToggle: (row: string | null) => void }) {
  return (
    <button type="button" className="drift-row" aria-expanded={isOpen} aria-controls={isOpen ? controls : undefined} onClick={() => onToggle(isOpen ? null : difference.id)}>
      <b>
        <Sentence>{difference.statement}</Sentence>
      </b>
      <small>{words}</small>
      <Icon.Caret size={14} aria-hidden="true" />
    </button>
  );
}

/** An answer that decides the difference at once: its label, and what follows from it. */
export function Answer({ answer, disabled, onClick }: { answer: DriftAnswer; disabled: boolean; onClick: () => void }) {
  return (
    <button type="button" className="drift-answer" disabled={disabled} onClick={onClick}>
      <b>
        <Sentence>{answer.label}</Sentence>
      </b>
      <span>
        <Sentence>{answer.consequence}</Sentence>
      </span>
    </button>
  );
}

/** DRV-FR-QITE, DRV-FR-KMMA: no row that shows can be answered now, so the step has nothing to send. */
export function ContinueAct({ id }: { id: string }) {
  return (
    <button type="button" className="btn btn--primary" onClick={() => leaveDriftSet(id)}>
      Continue
    </button>
  );
}

/** DRV-FR-ZLVO: the link of a quote. A quote with no file stands in the text of its plan item. */
function PlaceLink({ path, line, ref, isHld }: Pick<DriftSide, "path" | "ref"> & { line?: number | null; isHld?: boolean }) {
  if (path === null) return ref === null ? null : <PlanItemLink itemId={ref} />;
  return <Link onClick={() => (isHld && ref ? openHldFile(path, { featureId: ref }) : openProjectFile(path))}>{placeWords({ path, line, ref })}</Link>;
}

/** DRV-FR-ZLVO: the plan item of a feature, by its name. A quote of it stands in the text of the item. */
function PlanItemLink({ itemId }: { itemId: string }) {
  const item = useFactoryLoad("factory_plan", loadFactoryPlan, { enabled: true, events: ["factory"] }).data?.byId.get(itemId);
  const open = () => (item?.kind === "feature" ? openFactoryTab({ kind: "plan_feature", itemId }) : routeFactoryFromTab({ kind: "plan_item", itemId }));
  return <Link onClick={open}>{item ? `${item.name} in the plan` : "Open it in the plan"}</Link>;
}

/** DRV-FR-ZLVO: what each level says. */
export function Says({ sides }: { sides: readonly DriftSide[] }) {
  return (
    <dl className="drift-says" data-testid="drift-says">
      {sides.map((side, i) => (
        <div key={i}>
          <dt>{LEVEL_NAMES[side.level]}</dt>
          <dd>
            {side.quote === null ? (
              <span className="drift-says__none">Says nothing about it.</span>
            ) : (
              <>
                <span className="drift-says__quote" data-level={side.level}>
                  {side.quote}
                </span>
                <PlaceLink path={side.path} line={side.line} ref={side.ref} isHld={side.level === "hld"} />
              </>
            )}
          </dd>
        </div>
      ))}
    </dl>
  );
}

/** DRV-FR-GNRR: the behaviors of a part that no test proves. */
export function Behaviors({ behaviors }: { behaviors: readonly DriftBehavior[] }) {
  return (
    <ul className="drift-behaviors" data-testid="drift-behaviors">
      {behaviors.map(({ text, quote, path, ref }, i) => (
        <li key={i}>
          <span>
            <Sentence>{text}</Sentence>
          </span>
          {quote && <span className="drift-behaviors__quote">{quote}</span>}
          <PlaceLink path={path} ref={ref} />
        </li>
      ))}
    </ul>
  );
}

export function ShowSays({ sides, beside }: { sides: readonly DriftSide[]; beside?: ReactNode }) {
  const [isOpen, setIsOpen] = useState(false);
  return (
    <>
      <div className="drift-links">
        {beside}
        <button type="button" className="drift-link" aria-expanded={isOpen} onClick={() => setIsOpen((open) => !open)}>
          {isOpen ? "Hide what each one says" : "Show what each one says"}
        </button>
      </div>
      {isOpen && <Says sides={sides} />}
    </>
  );
}

/** How many edits show before the author asks for the others. */
const FIRST_EDITS = 2;

/** Above this count of characters, an edit is no sentence that the author reads in passing. */
const LONG_EDIT = 800;
/** The first line of a diagram, or an arrow, because an edit can hold a piece of one. */
const DIAGRAM = /^\s*(?:```mermaid|flowchart|graph|sequenceDiagram|stateDiagram|classDiagram|erDiagram|gantt|mindmap|timeline|journey|C4)|(?:--|==|-\.-|->)>/m;

function EditView({ edit }: { edit: HldEdit }) {
  const isDiagram = DIAGRAM.test(edit.old) || DIAGRAM.test(edit.new);
  const [isShown, setIsShown] = useState(!isDiagram && edit.old.length + edit.new.length <= LONG_EDIT);
  const box = useRef<HTMLDivElement>(null);
  if (!isShown) {
    // The link goes away, so the text takes the focus (DRV-FR-VWEJ).
    const show = () => {
      setIsShown(true);
      box.current?.focus();
    };
    return (
      <div ref={box} tabIndex={-1}>
        <p className="drift-edits__more">
          {isDiagram ? "A diagram changes too." : "A long text changes too."} <Link onClick={show}>Show it</Link>
        </p>
      </div>
    );
  }
  return (
    <div ref={box} tabIndex={-1}>
      {edit.old === "" && edit.heading && <p className="drift-edits__place">New under {edit.heading}</p>}
      <TextDiff before={edit.old} after={edit.new} />
    </div>
  );
}

/** DRV-FR-ZACW: the edits, with the removed and the added words marked. */
export function Edits({ edits }: { edits: readonly HldEdit[] }) {
  const [isWhole, setIsWhole] = useState(false);
  const shown = isWhole || edits.length <= FIRST_EDITS + 1 ? edits : edits.slice(0, FIRST_EDITS);
  const box = useRef<HTMLDivElement>(null);
  const showAll = () => {
    setIsWhole(true);
    box.current?.focus();
  };
  return (
    <div className="drift-edits" ref={box} tabIndex={-1}>
      {shown.map((edit, i) => (
        <EditView key={i} edit={edit} />
      ))}
      {shown.length < edits.length && <Link onClick={showAll}>Show the other {edits.length - shown.length}</Link>}
    </div>
  );
}

/** DRV-FR-KMMA: why the answer was refused and what helps, that the agent writes the text again, or that the text is new. */
export function TextState({ id, difference, refusal, isFresh, isBusy, onShowFile }: {
  id: string;
  difference: DriftDifference;
  refusal: DriftRefusal | undefined;
  isFresh: boolean;
  isBusy: boolean;
  onShowFile: (path: string) => void;
}) {
  const agent = useDefaultAgentName();
  if (difference.rewriting) {
    return (
      <p className="drift-state" role="status">
        {agent} writes it again.
      </p>
    );
  }
  if (!refusal) return isFresh ? <p className="drift-state">This text is new. {agent} wrote it again.</p> : null;
  const { text, act } = refusalWords(refusal, agent);
  const path = editsOf(difference, refusal.answer)[0]?.path;
  const help = refusal.code === "text_changed" ? () => void rewriteDifference(id, difference.id) : path ? () => onShowFile(path) : null;
  return (
    <p className="drift-refusal" role="alert">
      {text}{" "}
      {act && help && (
        <Link disabled={isBusy} onClick={help}>
          {act}
        </Link>
      )}
    </p>
  );
}

/** DRV-FR-WSFY: one line, and the things that were not checked behind it. */
export function NotChecked({ parts }: { parts: readonly DriftPart[] }) {
  const [isOpen, setIsOpen] = useState(false);
  const list = useId();
  const groups = notCheckedIn(parts);
  if (groups.length === 0) return null;
  return (
    <div className="drift-left">
      <p>
        {notCheckedWords(groups.reduce((n, group) => n + group.things.length, 0))}{" "}
        <button type="button" className="drift-link" aria-expanded={isOpen} aria-controls={isOpen ? list : undefined} onClick={() => setIsOpen((open) => !open)}>
          {isOpen ? "Hide them" : "Show them"}
        </button>
      </p>
      {isOpen && (
        <dl id={list}>
          {groups.map(({ title, things }, i) => (
            <div key={i}>
              <dt>{title}</dt>
              {things.map(({ what, why }, n) => (
                <dd key={n}>
                  <Sentence>{what}</Sentence>
                  <small>
                    <Sentence>{why}</Sentence>
                  </small>
                </dd>
              ))}
            </div>
          ))}
        </dl>
      )}
    </div>
  );
}
