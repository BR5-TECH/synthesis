/**
 * What the page shows at rest (`DSH-dashboard.md`): what changed since the last
 * visit (DSH-FR-BGUK to DSH-FR-RNZW), the open topics (DSH-FR-JVXV to
 * DSH-FR-JWNA), the line of the cut (DSH-FR-NUTW), and the first text of a
 * conversation with no message (DSH-FR-CCGI).
 */
import { useState, type ReactNode } from "react";

import type { InboxItem } from "../../../types";
import type { Topic } from "../../../types/conversation";
import { Icon } from "../../icons";
import { OverflowMenu } from "../../OverflowMenu";
import { dayWords, sinceWords, type ChangeRow } from "./talkModel";

const CHANGES_SHOWN = 6;
const TOPICS_SHOWN = 5;

/** DSH-FR-NUTW: the ordinary thin line of a day, which opens the earlier messages. */
export function CutLine({ day, topic, onOpen }: { day: string; topic: string | null; onOpen: () => void }) {
  const words = topic ? `${day}, ${topic}` : day;
  return (
    <div className="dash-cut">
      <span aria-hidden="true" />
      <button type="button" aria-label={`Show earlier messages. ${words}`} data-testid="cut-line" onClick={onOpen}>
        <Icon.CaretUp size={12} />
        {words}
      </button>
      <span aria-hidden="true" />
    </div>
  );
}

export function Changes({
  since,
  rows,
  now,
  onOpen,
  onUpdatePlan,
}: {
  since: string;
  rows: readonly ChangeRow[];
  now: Date;
  onOpen: (row: ChangeRow) => void;
  onUpdatePlan: () => void;
}) {
  const [all, setAll] = useState(false);
  if (rows.length === 0) return null;
  const shown = all ? rows : rows.slice(0, CHANGES_SHOWN);
  return (
    <section className="dash-changes" aria-label="What changed" data-testid="changes">
      <h3 className="dash-section-title">Since {sinceWords(since, now)}</h3>
      <ul>
        {shown.map((row) => (
          <li key={row.key}>
            <span className="dash-changes__word">{row.word}</span>
            <span>
              {row.before}
              {row.name !== null &&
                (row.open ? (
                  <button type="button" className="dash-link" onClick={() => onOpen(row)}>
                    {row.name}
                  </button>
                ) : (
                  row.name
                ))}
              {row.after}
              {row.outside && (
                <>
                  {" "}
                  <button type="button" className="dash-link" onClick={onUpdatePlan}>
                    Update the plan
                  </button>
                </>
              )}
            </span>
          </li>
        ))}
      </ul>
      {rows.length > shown.length && (
        <button type="button" className="dash-more" onClick={() => setAll(true)}>
          {rows.length - shown.length} more
        </button>
      )}
    </section>
  );
}

/**
 * TPL-FR-QHKG: the topic that the question set of a discussion belongs to: the one
 * that it was recorded with, else the open topic of the discussion with the newest
 * message. The core uses the same rule.
 */
export function topicOfSet(topics: readonly Topic[], discussionId: string | null, recorded?: string | null): Topic | null {
  const here = topics.filter((t) => t.state === "open" && t.discussionId === discussionId);
  if (recorded) return here.find((t) => t.id === recorded) ?? null;
  return here.reduce<Topic | null>((newest, t) => (newest === null || t.lastAt > newest.lastAt ? t : newest), null);
}

/** DSH-FR-JNMK: the item that waits for the decision of a topic, or null. `asked` is the topic of the question set. */
export function decisionOf(topic: Topic, inbox: readonly InboxItem[], asked: string | null): "questions" | InboxItem | null {
  if (asked !== null && topic.id === asked) return "questions";
  const words = `${topic.title} ${topic.waitsFor ?? ""}`.toLowerCase();
  return inbox.find((i) => i.title.trim() !== "" && words.includes(i.title.trim().toLowerCase())) ?? null;
}

export function StillOpen({
  topics,
  now,
  actionOf,
  onAct,
  onDrop,
}: {
  topics: readonly Topic[];
  now: Date;
  actionOf: (topic: Topic) => "Decide" | "Continue";
  onAct: (topic: Topic) => void;
  onDrop: (topic: Topic) => void;
}) {
  const [all, setAll] = useState(false);
  if (topics.length === 0) return null;
  const shown = all ? topics : topics.slice(0, TOPICS_SHOWN);
  const facts = (topic: Topic): string => {
    const day = dayWords(topic.startedAt, now);
    const since = `since ${day === "Today" || day === "Yesterday" ? day.toLowerCase() : day}`;
    return [since, topic.waitsFor, topic.place ? `in ${topic.place}` : null].filter(Boolean).join(", ");
  };
  return (
    <section className="dash-open" aria-label="Still open" data-testid="still-open">
      <h3 className="dash-section-title">Still open</h3>
      <ul>
        {shown.map((topic) => (
          <li key={topic.id}>
            <span className="dash-open__text">
              {topic.title} <small>{facts(topic)}</small>
            </span>
            <button type="button" className="dash-link" aria-label={`${actionOf(topic)}: ${topic.title}`} onClick={() => onAct(topic)}>
              {actionOf(topic)}
            </button>
            <OverflowMenu
              floating
              label={`More for ${topic.title}`}
              toggleClassName="dash-open__menu"
              entries={[{ label: "Not needed any more", onSelect: () => onDrop(topic) }]}
            />
          </li>
        ))}
      </ul>
      {topics.length > shown.length && (
        <button type="button" className="dash-more" onClick={() => setAll(true)}>
          {topics.length - shown.length} more
        </button>
      )}
    </section>
  );
}

/** DSH-FR-CCGI: the application writes this text, and stores it nowhere. */
export function FirstText({
  agent,
  hasHld,
  onReadRepository,
  onStartFromDocument,
}: {
  agent: string;
  hasHld: boolean;
  onReadRepository: () => void;
  onStartFromDocument: () => void;
}): ReactNode {
  return (
    <div className="dash-first" data-testid="first-text">
      <p className="dash-first__who">{agent}</p>
      {hasHld ? (
        <p>I know the design and the plan of this project. Ask me where it is, or tell me what to work on.</p>
      ) : (
        <>
          <p>
            This project has no high-level design yet. Tell me what you want to build, in your own words. I can also read
            the repository first, or start from a document that you have.
          </p>
          <div className="dash-first__acts">
            <button type="button" className="btn btn--default btn--sm" onClick={onReadRepository}>
              Read the repository
            </button>
            <button type="button" className="btn btn--default btn--sm" onClick={onStartFromDocument}>
              Start from a document…
            </button>
          </div>
        </>
      )}
    </div>
  );
}
