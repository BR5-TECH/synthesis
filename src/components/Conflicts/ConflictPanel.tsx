/**
 * The conflict panel (`CFP-conflict-panel.md`): every thing of the project that two
 * people changed at the same time, as a list of questions. One row is open. The
 * same panel stands in the side of the Dashboard and in its tab.
 */
import { useEffect, useId, useRef, useState, type FormEvent } from "react";

import { createDraft, saveDraftFileContents } from "../../api";
import { logInfo, logWarn } from "../../logging";
import { setMessageSubject } from "../../state/messageSubject";
import {
  answered,
  askConflictFocus,
  closeConflicts,
  decideConflicts,
  endConflictFocus,
  isConflictFocusAsked,
  isOpen,
  openConflict,
  refreshConflicts,
  undoConflict,
  takeAnswersOfAgent,
  useConflicts,
} from "../../state/conflicts";
import type { Conflict, ConflictList, ConflictUse } from "../../types";
import { AgentMark } from "../Dashboard/AgentMark";
import { folderOfTask } from "./folder";
import {
  answerWords,
  aroundPassage,
  decidedWords,
  headOf,
  itemOf,
  noticeWords,
  othersOf,
  placeOf,
  questionOf,
  refusalWords,
  shortName,
  valueWords,
  viewOf,
} from "./model";
import { ConflictBody } from "./views";

export interface ConflictPanelProps {
  /** The name of the default agent, or null where none can answer. */
  agent: string | null;
  /** CFP-FR-EDFF: a turn of the agent runs. */
  isReading?: boolean;
  /** CFP-FR-STJB: open the thing. Null for one that has no tab. */
  openerOf?: (conflict: Conflict) => (() => void) | null;
  /** CFP-FR-YMCK: the composer of the conversation, which takes the subject. */
  onDiscuss?: () => void;
  /** The panel closed itself at the end. */
  onClose?: () => void;
}

export function ConflictPanel({ agent, isReading = false, openerOf, onDiscuss, onClose }: ConflictPanelProps) {
  const view = useConflicts();
  const root = useRef<HTMLDivElement>(null);
  const { list, moved } = view;
  // CFP-FR-VIUZ, CFP-FR-OJZC: after an act, and when the author opens the panel, the
  // focus goes to the open question, or to the panel.
  const seen = useRef(moved);
  const lastOpen = useRef(view.openId);
  const isRead = list !== null;
  useEffect(() => {
    if (!isRead || (seen.current === moved && !isConflictFocusAsked())) return;
    seen.current = moved;
    const find = (selector: string) => root.current?.querySelector<HTMLElement>(selector);
    const closed = view.openId === null && lastOpen.current ? find(`[data-conflict="${CSS.escape(lastOpen.current)}"]`) : null;
    const field = view.refused.size > 0 ? find(".cfl-own :is(input, textarea)") : null;
    const target = field ?? find(".cfl-open__question") ?? closed ?? root.current;
    // The answers of the row come into view, and then its question where not all fits.
    find(".cfl-open")?.scrollIntoView?.({ block: "nearest" });
    target?.focus();
    target?.scrollIntoView?.({ block: "nearest" });
    // A panel behind another tab takes no focus, so the one in view still can.
    if (target && document.activeElement === target) endConflictFocus();
  }, [moved, isRead, view.openId, view.refused]);
  // CFP-FR-OBDO: a row that the author closed keeps the focus.
  useEffect(() => {
    if (view.openId !== null) lastOpen.current = view.openId;
  }, [view.openId]);

  if (list === null) {
    return (
      <div className="cfl" data-testid="conflicts">
        {view.failed ? (
          <div className="cfl__empty" role="alert">
            <p>The conflicts could not be read.</p>
            <button type="button" className="btn btn--default btn--sm" onClick={() => void refreshConflicts()}>
              Try again
            </button>
          </div>
        ) : (
          <p className="cfl__empty">Reading…</p>
        )}
      </div>
    );
  }

  const open = list.conflicts.filter(isOpen);
  const decided = list.conflicts.length - open.length;
  const isDone = open.length === 0;
  const answers = agent ? answered(list) : [];
  const allBusy = answers.some((c) => view.busy.has(c.id));
  return (
    <div className="cfl" ref={root} tabIndex={-1} data-takes-focus data-testid="conflicts">
      <p className="sr-only" role="status" aria-live="polite">
        {view.said}
      </p>
      {!isDone && <p className="cfl__intro">{introWords(list)}</p>}
      <div className="cfl__list">
        {list.notices.map((notice) => (
          <div key={notice.id} className="cfl-row" data-notice data-testid="conflict-notice">
            <span className="cfl-row__main">
              <strong>
                {shortName(notice.now.by)} decided over your change
              </strong>
              <small>{noticeWords(notice.unit, notice.now.value, notice)}</small>
            </span>
            {openerOf && openerOf(asConflict(notice)) && (
              <button type="button" className="btn btn--ghost btn--sm" onClick={openerOf(asConflict(notice)) ?? undefined}>
                Open
              </button>
            )}
          </div>
        ))}
        {list.conflicts.map((conflict) =>
          conflict.decision ? (
            <DecidedRow key={conflict.id} conflict={conflict} list={list} isBusy={view.busy.has(conflict.id)} />
          ) : view.openId === conflict.id ? (
            <OpenRow
              key={conflict.id}
              conflict={conflict}
              list={list}
              agent={agent}
              isReading={isReading}
              isBusy={view.busy.has(conflict.id)}
              isRenewed={view.renewed.has(conflict.id)}
              refused={view.refused.get(conflict.id) ?? null}
              onOpenPlace={openerOf?.(conflict) ?? null}
              onDiscuss={onDiscuss}
            />
          ) : (
            <ClosedRow key={conflict.id} conflict={conflict} list={list} agent={agent} isReading={isReading} />
          ),
        )}
        {isDone && list.conflicts.length === 0 && list.notices.length === 0 && (
          <p className="cfl__empty">Nothing has two versions. When two people change the same thing, it waits here for you.</p>
        )}
      </div>
      {(list.conflicts.length > 0 || list.notices.length > 0) && (
        <footer className="cfl__foot">
          <span className="cfl__count">
            {list.conflicts.length > 0 ? `${decided} of ${list.conflicts.length} decided` : "Nothing waits for you"}
          </span>
          {answers.length > 0 && agent && (
            <button type="button" className="btn btn--default btn--sm" disabled={allBusy} onClick={() => void takeAnswersOfAgent()}>
              {answers.length === 1 ? `Use the answer of ${agent}` : `Use the ${answers.length} answers of ${agent}`}
            </button>
          )}
          {isDone && (
            <button
              type="button"
              className="btn btn--default btn--sm"
              onClick={() => {
                void closeConflicts();
                onClose?.();
              }}
            >
              Close
            </button>
          )}
        </footer>
      )}
    </div>
  );
}

/** A notice in the shape that the words and the openers read. */
const asConflict = (notice: ConflictList["notices"][number]): Conflict => ({
  id: notice.id,
  unit: notice.unit,
  piece: notice.piece,
  before: null,
  inUse: notice.now,
  waiting: notice.was,
  shared: true,
});

/** CFP-FR-DNOL. */
function introWords(list: ConflictList): string {
  const open = list.conflicts.filter(isOpen);
  const others = othersOf(open);
  const who = others.length === 1 ? shortName(others[0]) : null;
  const first = who
    ? `${who} shared first, so everybody uses that version. Yours waits until you decide.`
    : "Everybody uses the shared versions. Yours wait until you decide.";
  const held = open.every((c) => !c.shared) ? "You have edits that are not shared, and somebody changed the same passages." : first;
  if (list.joined === 0) return held;
  return `${held} ${list.joined === 1 ? "1 other change" : `${list.joined} other changes`} joined with no conflict.`;
}

const smallPlace = (conflict: Conflict, list: ConflictList) => placeOf(conflict, itemOf(conflict, list.plan)).text;

function ClosedRow({ conflict, list, agent, isReading }: { conflict: Conflict; list: ConflictList; agent: string | null; isReading: boolean }) {
  const answer = agent ? answerWords(conflict, list.plan) : null;
  return (
    <button type="button" className="cfl-row" aria-expanded={false} data-conflict={conflict.id} data-testid="conflict-row" onClick={() => openConflict(conflict.id)}>
      <span className="cfl-row__main">
        <strong>{questionOf(conflict, list.plan)}</strong>
        <small>{smallPlace(conflict, list)}</small>
      </span>
      <span className="cfl-row__answer">
        {answer ? (
          <>
            <AgentMark size={12} />
            <span className="sr-only">{agent} says: </span>
            {answer}
          </>
        ) : agent && isReading && !conflict.suggestion ? (
          `${agent} reads`
        ) : (
          "needs your answer"
        )}
      </span>
    </button>
  );
}

function DecidedRow({ conflict, list, isBusy }: { conflict: Conflict; list: ConflictList; isBusy: boolean }) {
  const question = questionOf(conflict, list.plan);
  return (
    <div className="cfl-row" data-decided data-testid="conflict-decided">
      <span className="cfl-row__main">
        <strong>{question}</strong>
        <small>{smallPlace(conflict, list)}</small>
      </span>
      <span className="cfl-row__answer">{decidedWords(conflict, list.plan)}</span>
      <button type="button" className="btn btn--ghost btn--sm" aria-label={`Undo: ${question}`} disabled={isBusy} onClick={() => void undoConflict(conflict.id)}>
        Undo
      </button>
    </div>
  );
}

function OpenRow({
  conflict,
  list,
  agent,
  isReading,
  isBusy,
  isRenewed,
  refused,
  onOpenPlace,
  onDiscuss,
}: {
  conflict: Conflict;
  list: ConflictList;
  agent: string | null;
  isReading: boolean;
  isBusy: boolean;
  isRenewed: boolean;
  refused: string | null;
  onOpenPlace: (() => void) | null;
  onDiscuss?: () => void;
}) {
  const id = useId();
  const [own, setOwn] = useState<string | null>(null);
  const [failed, setFailed] = useState(false);
  const heading = useRef<HTMLHeadingElement>(null);
  // The field goes, so the focus goes back to the question.
  const leaveOwn = () => {
    setOwn(null);
    heading.current?.focus();
  };
  const { plan } = list;
  const place = placeOf(conflict, itemOf(conflict, plan));
  const { section } = aroundPassage(conflict);
  const placeText = section ? `${place.text}, ${section}` : place.text;
  const question = questionOf(conflict, plan);
  const suggestion = agent ? conflict.suggestion : undefined;
  const take = (use: ConflictUse, text?: string) => decideConflicts([{ conflict, use, text }]);
  const ownKind = ownKindOf(conflict);

  // CFP-FR-USVT: the edits get a task of their own, and the implemented text stays. A
  // second try writes into the task of the first one.
  const [isMaking, setIsMaking] = useState(false);
  const made = useRef<{ id: string; file: string } | null>(null);
  const newTask = async () => {
    setFailed(false);
    setIsMaking(true);
    try {
      if (!made.current) {
        const task = await createDraft({ name: `${conflict.unit.name}, part 2`, folder: folderOfTask(conflict.unit.path) });
        made.current = { id: task.draft.id, file: task.file };
      }
      await saveDraftFileContents(made.current.id, made.current.file, String(conflict.waiting.value ?? ""));
      logInfo(["frontend"], "a task was made from the edits of a conflict", {});
      await take("in_use");
    } catch {
      logWarn(["frontend", "backend"], "the task for the edits of a conflict was not made", {});
      setFailed(true);
    } finally {
      setIsMaking(false);
    }
  };

  const discuss = () => {
    const both = [conflict.inUse, conflict.waiting].map((v) => `${v.you ? "You" : v.by}: ${plainValue(conflict, v.value, list)}`);
    setMessageSubject({ label: question, quote: { text: both.join("\n"), from: placeText } });
    onDiscuss?.();
  };

  return (
    <section
      className="cfl-open"
      aria-labelledby={id}
      aria-busy={isBusy || undefined}
      data-testid="conflict-open"
      data-view={viewOf(conflict)}
      onKeyDown={(e) => {
        if (e.key !== "Escape" || e.defaultPrevented) return;
        e.preventDefault();
        e.stopPropagation();
        if (own !== null) leaveOwn();
        else openConflict(null);
      }}
    >
      <p className="cfl-open__place">
        <span className="cfl-chip" data-tone={place.tone ?? undefined}>
          {place.chip}
        </span>
        {onOpenPlace ? (
          <button type="button" className="cfl-open__link" onClick={onOpenPlace}>
            {placeText}
          </button>
        ) : (
          <span>{placeText}</span>
        )}
      </p>
      <h3 className="cfl-open__question" ref={heading} id={id} tabIndex={-1}>
        {question}
      </h3>
      {suggestion ? (
        <p className="cfl-open__reason">
          <AgentMark size={13} />
          <span>
            <span className="sr-only">{agent}: </span>
            {suggestion.reason}
          </span>
        </p>
      ) : (
        agent &&
        isReading && (
          <p className="cfl-open__reason" data-quiet>
            <AgentMark size={13} works />
            <span>{agent} looks for a reason. You can decide before.</span>
          </p>
        )
      )}
      {isRenewed && (
        <p className="cfl-open__note" role="alert">
          The value in use changed in the meantime. Nothing was saved. Look again, and decide.
        </p>
      )}
      {(refused || failed) && (
        <p className="cfl-open__note" data-tone="danger" role="alert">
          {failed ? "The new task could not be made. The edits still wait here." : refusalWords(refused ?? "")}
        </p>
      )}
      <ConflictBody conflict={agent ? conflict : { ...conflict, suggestion: undefined }} plan={plan} agent={agent} isBusy={isBusy || isMaking} onTake={(use, text) => void take(use, text)} onNewTask={() => void newTask()} />
      {(!conflict.shared || conflict.held) && (
        <p className="cfl-open__held">Your answer changes only your text. Nothing of this task is shared until you share it.</p>
      )}
      {own !== null ? (
        <OwnValue
          kind={ownKind ?? "text"}
          value={own}
          onChange={setOwn}
          isBusy={isBusy}
          onCancel={leaveOwn}
          onSave={() => void take("text", ownKind === "minutes" ? String(Math.round(Number(own) * MINUTE)) : own)}
        />
      ) : (
        <div className="cfl-open__acts">
          <button type="button" className="btn btn--ghost btn--sm" onClick={() => openConflict(null)}>
            Decide later
          </button>
          {agent && onDiscuss && (
            <button type="button" className="btn btn--ghost btn--sm" onClick={discuss}>
              Discuss
            </button>
          )}
          {ownKind && (
            <button
              type="button"
              className="btn btn--ghost btn--sm"
              disabled={isBusy}
              onClick={() => {
                const value = suggestion?.text ?? conflict.waiting.value ?? conflict.inUse.value ?? "";
                setOwn(String(ownKind === "minutes" ? Number(value) / MINUTE : value));
              }}
            >
              {OWN[ownKind].button}
            </button>
          )}
        </div>
      )}
    </section>
  );
}

const plainValue = (conflict: Conflict, value: unknown, list: ConflictList): string => {
  if (typeof value === "string") return value.trim();
  if (value && typeof value === "object") return "changed it";
  return value === null && conflict.piece.kind === "presence" ? "removed it" : valueWords(conflict, value, list.plan);
};

type OwnKind = "text" | "date" | "number" | "minutes" | "line";

const MINUTE = 60_000;

const OWN: Record<OwnKind, { button: string; label: string; type: string }> = {
  text: { button: "Edit the text…", label: "Your text", type: "text" },
  date: { button: "Another date…", label: "Your date", type: "date" },
  number: { button: "Another number…", label: "Your number", type: "number" },
  minutes: { button: "Another time…", label: "Your time, in minutes", type: "number" },
  line: { button: "Another value…", label: "Your value", type: "text" },
};

/** CFP-FR-SQJW: the pieces that take a value of the author. */
function ownKindOf(conflict: Conflict): OwnKind | null {
  if (conflict.piece.kind === "text") return "text";
  if (conflict.piece.kind !== "value") return null;
  if (viewOf(conflict) === "date") return "date";
  const values = [conflict.inUse.value, conflict.waiting.value];
  const key = conflict.piece.key[conflict.piece.key.length - 1];
  if (values.some((value) => typeof value === "number")) return key.endsWith("Ms") ? "minutes" : "number";
  return conflict.unit.kind !== "file_type" && ["name", "nickname", "title", "release"].includes(key) ? "line" : null;
}

function OwnValue({
  kind,
  value,
  onChange,
  isBusy,
  onCancel,
  onSave,
}: {
  kind: OwnKind;
  value: string;
  onChange: (value: string) => void;
  isBusy: boolean;
  onCancel: () => void;
  onSave: () => void;
}) {
  const { label, type } = OWN[kind];
  const form = useRef<HTMLFormElement>(null);
  useEffect(() => {
    // A new engine answers a promise, which is no clean-up of an effect.
    void form.current?.scrollIntoView?.({ block: "nearest" });
  }, []);
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (value.trim() !== "") onSave();
  };
  return (
    <form ref={form} className="cfl-own" onSubmit={submit}>
      <label>
        <span>{label}</span>
        {kind === "text" ? (
          <textarea className="textarea" rows={5} value={value} autoFocus onChange={(e) => onChange(e.target.value)} />
        ) : (
          <input className="input" type={type} step={kind === "minutes" ? "any" : undefined} value={value} autoFocus onChange={(e) => onChange(e.target.value)} />
        )}
      </label>
      <div className="cfl-own__acts">
        <button type="submit" className="btn btn--primary btn--sm" disabled={isBusy || value.trim() === ""}>
          Use this
        </button>
        <button type="button" className="btn btn--ghost btn--sm" onClick={onCancel}>
          Cancel
        </button>
      </div>
    </form>
  );
}

/** CFP-FR-OJZC: the panel in a tab of its own, with its name on top. */
export function ConflictsTab({ agent, ...props }: ConflictPanelProps) {
  const { list } = useConflicts();
  useEffect(() => askConflictFocus(), []);
  return (
    <div className="cfl-tab" data-testid="conflicts-tab">
      <h2 className="cfl-tab__title">{headOf(list)}</h2>
      <ConflictPanel agent={agent} {...props} />
    </div>
  );
}
