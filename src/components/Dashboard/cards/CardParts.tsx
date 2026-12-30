/**
 * The form of a decision card (`DCC-decision-cards.md` DCC-FR-NGIZ,
 * DCC-FR-JOVB, DCC-FR-PBFN, DCC-FR-EICT, DCC-FR-XMTY): the open card with its
 * facts and its acts, and the quiet line in its place when no act is left.
 */
import { useId, type ReactNode } from "react";

import type { DecisionEntry } from "../../../types/conversation";
import { Icon } from "../../icons";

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

/** A name that opens its thing, or the plain name where there is nothing to open. */
export function Name({ onOpen, children }: { onOpen?: (() => void) | null; children: ReactNode }) {
  return onOpen ? (
    <button type="button" className="dash-link" onClick={onOpen}>
      {children}
    </button>
  ) : (
    <>{children}</>
  );
}

/** DSH-FR-YDRX, DCC-FR-JOVB: what is no message and no open decision. It has no box. */
export function QuietLine({ children, action, at, time, testId = "quiet-line" }: {
  children: ReactNode;
  /** One act that is still possible, such as **Undo**. */
  action?: ReactNode;
  at?: string | null;
  /** The words of `at`, where the clock alone does not say it. */
  time?: string;
  testId?: string;
}) {
  return (
    <div className="dash-quiet" data-testid={testId}>
      <span className="dash-quiet__text">{children}</span>
      {action}
      {at && <time dateTime={at}>{time ?? clockOf(at)}</time>}
    </div>
  );
}

/** DCC-FR-XMTY: an item that waits for nobody any more. */
export function ClosedLine({ name, reason, onOpen }: { name: string; reason: string; onOpen?: () => void }) {
  return (
    <QuietLine testId="card-closed">
      Closed <Name onOpen={onOpen}>{name}</Name>. {reason}
    </QuietLine>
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
  drift: "Decided",
};

/** DCC-FR-PBFN: the result of a decision in one word. */
export function resultOf({ kind, outcome }: Pick<DecisionEntry, "kind" | "outcome">): string {
  if (outcome === "undone") return "Taken back";
  if (outcome === "refused") return kind === "follow_up" ? "Dismissed" : "Rejected";
  return DONE_WORDS[kind];
}

const answerOf = (entry: DecisionEntry): string | null => (entry.kind === "answer" ? (/^You answered: (.*)$/.exec(entry.words)?.[1] ?? null) : null);

/** DCC-FR-PBFN: a decided card. Its name opens the subject, where the facts are. */
export function DecidedCard({ entry, onOpen }: { entry: DecisionEntry; onOpen?: (entry: DecisionEntry) => void }) {
  const { subject } = entry;
  const answer = answerOf(entry);
  // A decision about the whole project has no name, so its words say what it was.
  const isProject = subject.kind === "project";
  return (
    <QuietLine at={entry.at} testId="decided-card">
      {isProject ? (
        entry.words
      ) : (
        <>
          {resultOf(entry)} <Name onOpen={onOpen && subject.ref !== null ? () => onOpen(entry) : null}>{subject.name}</Name>
          {answer && `: ${answer}`}
        </>
      )}
      {entry.reason && `: ${entry.reason}`}
    </QuietLine>
  );
}
