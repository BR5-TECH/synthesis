/**
 * The form of a decision card (`DCC-decision-cards.md` DCC-FR-NGIZ,
 * DCC-FR-PBFN, DCC-FR-EICT, DCC-FR-XMTY): the open card with its facts and its
 * acts, and the one line that it folds to.
 */
import { useId, useState, type ReactNode } from "react";

import type { DecisionEntry } from "../../../types/conversation";
import { Icon } from "../../icons";

export type CardTone = "ok" | "danger" | "quiet";

const pad = (n: number) => String(n).padStart(2, "0");

/** The local time of an instant, `13:06`. */
export function clockOf(iso: string): string {
  const at = new Date(iso);
  return Number.isNaN(at.getTime()) ? "" : `${pad(at.getHours())}:${pad(at.getMinutes())}`;
}

/** DCC-FR-NGIZ: one label with one value. A row with no value is not drawn. */
export type Fact = readonly [label: string, value: ReactNode];

export function OpenCard({
  title,
  aside,
  lead,
  facts = [],
  children,
  actions,
  note,
  error,
  onClose,
  testId,
}: {
  title: ReactNode;
  /** One line under the title. */
  lead?: string | null;
  /** A short fact at the end of the title, such as the minutes that are left. */
  aside?: ReactNode;
  facts?: readonly Fact[];
  children?: ReactNode;
  /** The acts of the author, the primary one first. */
  actions?: ReactNode;
  /** A quiet sentence at the end of the row of the acts. */
  note?: ReactNode;
  /** DCC-FR-EICT: why the core refused. */
  error?: ReactNode;
  /** DCC-FR-UOJW: only the card that the author opened can be closed. */
  onClose?: () => void;
  testId?: string;
}) {
  const id = useId();
  const shown = facts.filter(([, value]) => value !== null && value !== undefined && value !== "");
  return (
    <section className="dash-card" aria-labelledby={id} data-testid={testId}>
      <div className="dash-card__head">
        <h3 className="dash-card__title" id={id}>
          {title}
        </h3>
        {aside && <span className="dash-card__aside">{aside}</span>}
        {onClose && (
          <button type="button" className="btn btn--ghost btn--icon-xs" aria-label="Close this card" title="Close" onClick={onClose}>
            <Icon.X size={12} />
          </button>
        )}
      </div>
      {(shown.length > 0 || children || lead) && (
        <div className="dash-card__body">
          {lead && <p className="dash-card__text">{lead}</p>}
          {shown.length > 0 && (
            <dl className="dash-card__facts">
              {shown.map(([label, value]) => (
                <div key={label}>
                  <dt>{label}</dt>
                  <dd>{value}</dd>
                </div>
              ))}
            </dl>
          )}
          {children}
        </div>
      )}
      {error && (
        <p className="dash-card__error" role="alert">
          {error}
        </p>
      )}
      {actions && (
        <div className="dash-card__acts">
          {actions}
          {note && <span className="dash-card__note">{note}</span>}
        </div>
      )}
    </section>
  );
}

/** DCC-FR-PBFN: the line of a card that is decided, or that waits for nobody any more. */
export function FoldedCard({
  word,
  tone,
  text,
  strong,
  at,
  action,
  details,
  testId = "decided-card",
}: {
  word: string;
  tone: CardTone;
  text: string;
  /** The answer, in bold. */
  strong?: string | null;
  at?: string | null;
  /** One act that is still possible, such as **Undo**. */
  action?: ReactNode;
  /** What shows again when the author activates the line. */
  details?: ReactNode;
  testId?: string;
}) {
  const [open, setOpen] = useState(false);
  const body = (
    <>
      <span className="dash-done__word" data-tone={tone}>
        {word}
      </span>
      <span className="dash-done__text">
        {text}
        {strong && (
          <>
            {" "}
            <b>{strong}</b>
          </>
        )}
      </span>
    </>
  );
  return (
    <div className="dash-done" data-testid={testId}>
      <div className="dash-done__line">
        {details ? (
          <button type="button" className="dash-done__open" aria-expanded={open} onClick={() => setOpen((v) => !v)}>
            {body}
          </button>
        ) : (
          <span className="dash-done__open">{body}</span>
        )}
        {action}
        {at && <time dateTime={at}>{clockOf(at)}</time>}
      </div>
      {open && <div className="dash-done__more">{details}</div>}
    </div>
  );
}

const DONE_WORDS: Record<DecisionEntry["kind"], string> = {
  answer: "Answered",
  go: "Go given",
  start: "Started",
  approve: "Approved",
  merge: "Merged",
  send_back: "Sent back",
  restart: "Started again",
  discard: "Discarded",
  edits: "Accepted",
  plan: "Accepted",
  queue: "Accepted",
  focus: "Goal set",
  follow_up: "Accepted",
  limit: "Limit set",
  resume: "Resumed",
  topic: "Decided",
};

/** DCC-FR-PBFN: the result of a decision in one word, with its tone. */
export function resultOf(entry: Pick<DecisionEntry, "kind" | "outcome" | "subject">): { word: string; tone: CardTone } {
  if (entry.outcome === "undone") return { word: "Taken back", tone: "quiet" };
  if (entry.outcome === "refused") return { word: entry.kind === "follow_up" ? "Dismissed" : "Rejected", tone: "quiet" };
  // A decision about the whole project has no name, so its words say what it was.
  if (entry.subject.kind === "project" && entry.kind !== "answer") return { word: "Decided", tone: "ok" };
  if (entry.kind === "send_back" || entry.kind === "discard") return { word: DONE_WORDS[entry.kind], tone: "quiet" };
  return { word: DONE_WORDS[entry.kind], tone: "ok" };
}

/** The words of an entry with no `You …:` at their start, because the result word says it. */
export function subjectWords(entry: DecisionEntry): { text: string; strong: string | null } {
  if (entry.kind === "answer") {
    const answer = /^You answered: (.*)$/.exec(entry.words)?.[1] ?? null;
    return { text: entry.subject.kind === "project" ? "" : entry.subject.name, strong: answer };
  }
  if (entry.subject.kind === "project") return { text: entry.words, strong: null };
  return { text: entry.subject.name, strong: null };
}

export function DecidedCard({
  entry,
  action,
  details,
  onOpen,
}: {
  entry: DecisionEntry;
  action?: ReactNode;
  details?: ReactNode;
  /** DCC-FR-PBFN: open the subject, where its facts are. */
  onOpen?: (entry: DecisionEntry) => void;
}) {
  const { word, tone } = resultOf(entry);
  const { text, strong } = subjectWords(entry);
  return <FoldedCard word={word} tone={tone} text={text} strong={strong} at={entry.at} action={action} details={
    details ?? (
      <>
        {entry.words}
        {entry.reason && <q className="dash-done__reason">{entry.reason}</q>}
        {onOpen && entry.subject.ref !== null && (
          <>
            {" "}
            <button type="button" className="dash-link" onClick={() => onOpen(entry)}>
              Open {entry.subject.name}
            </button>
          </>
        )}
      </>
    )
  } />;
}
