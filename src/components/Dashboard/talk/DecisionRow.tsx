/**
 * The decisions between two messages (`DSH-dashboard.md` DSH-FR-SFTB, DSH-FR-QWVA,
 * DSH-FR-HKZM, DSH-FR-BNTE): one quiet line, which opens the list of them.
 */
import { useMemo, useState } from "react";

import type { DecisionEntry } from "../../../types/conversation";
import { Icon } from "../../icons";
import { Name, QuietLine } from "../cards/CardParts";
import { decisionGroups, decisionSummary, decisionTimes, lineWords } from "./talkModel";

/** DSH-FR-BNTE: the words of one decision, with its name as the link. */
function OneDecision({ entry, time, onOpen }: { entry: DecisionEntry; time: string; onOpen: (entry: DecisionEntry) => void }) {
  const { words, subject } = entry;
  const at = subject.ref === null ? -1 : words.indexOf(subject.name);
  return (
    <QuietLine at={entry.at} time={time} testId="decision-line">
      {at < 0 ? (
        words
      ) : (
        <>
          {words.slice(0, at)}
          <Name onOpen={() => onOpen(entry)}>{subject.name}</Name>
          {words.slice(at + subject.name.length)}
        </>
      )}
      {entry.reason && `: ${entry.reason}`}
    </QuietLine>
  );
}

export function DecisionRow({ entries, now, under, onOpen }: {
  /** The decisions, the oldest first. There is at least one. */
  entries: readonly DecisionEntry[];
  now: Date;
  /** The instant of the message that gives the line of the day above the row. */
  under: string | null;
  onOpen: (entry: DecisionEntry) => void;
}) {
  const [open, setOpen] = useState(false);
  const groups = useMemo(() => decisionGroups(entries), [entries]);
  const timeOf = decisionTimes(entries, now, under);
  if (entries.length === 1) return <OneDecision entry={entries[0]} time={timeOf(entries[0].at)} onOpen={onOpen} />;
  const [from, to] = [timeOf(entries[0].at), timeOf(entries[entries.length - 1].at)];
  return (
    <div className="dash-decisions" data-testid="decision-row">
      <button type="button" className="dash-fold" aria-expanded={open} onClick={() => setOpen((shown) => !shown)}>
        <Icon.Caret size={12} aria-hidden="true" />
        <span>{decisionSummary(entries, groups)}</span>
        <span className="dds-stream__time">{from === to ? from : `${from} – ${to}`}</span>
      </button>
      {open && (
        <div className="dash-decisions__list">
          {groups.map(({ key, title, opens, lines }) => (
            <section key={key} aria-label={title}>
              {/* A decision about the project has its words as the title, so the line alone stands. */}
              {title !== lines[0].text && (
                <div className="dash-decisions__title">
                  <Name onOpen={opens && (() => onOpen(opens))}>{title}</Name>
                </div>
              )}
              {lines.map((line) => (
                <p key={line.at + line.text}>
                  <time dateTime={line.at}>{timeOf(line.at)}</time>
                  <span>{lineWords(line)}</span>
                </p>
              ))}
            </section>
          ))}
        </div>
      )}
    </div>
  );
}
