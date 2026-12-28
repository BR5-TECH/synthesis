/**
 * Task information (`specifications/ui/DFI-task-information.md`).
 *
 * The surface that answers "what did this task cost?". A centred modal overlay
 * showing one task's **captured lifetime totals** and its **GitHub publication
 * record**: it decides nothing, changes nothing, and starts nothing, and dismissing it leaves the
 * task, its conversations, its graduation runs, and its history exactly as they
 * were (DFI-FR-LTJA, DFI-FR-EBIL).
 *
 * Every figure comes from the one read and none is calculated here
 * (DFI-FR-RQVE): the surface adds nothing, treats no unavailable bucket as a
 * zero, and reads a total's availability from the payload. A total the
 * application did not capture is stated as **not captured** and one whose record
 * is damaged or partial carries a marker saying so — never a `0`, a dash, a
 * blank, or an omitted row, because a zero is a claim and these are not
 * (DFI-FR-HSYB).
 */
import { useCallback, useEffect, useRef, useState } from "react";

import { getTaskPublication, openPublicationIssue, readTaskStatistics } from "../api";
import { onTaskPublicationChanged, onTaskStatisticsChanged } from "../events";
import { logWarn } from "../logging";
import type {
  TaskPublicationView,
  TaskStatistics,
  Measure,
  PublicationRecord,
  TokenPair,
} from "../types";
import { Icon } from "./icons";
import { describePublicationChoice } from "../state/publicationChoice";
import { useModalFocus } from "../hooks/useModalFocus";

/**
 * DFI-FR-BZQN / DFI-FR-TRXG / DFI-FR-WQLE / DFI-FR-KAVX: the publication group.
 *
 * The current record leads it under its own subheading, then every earlier
 * record newest first. It is read-only: no record can be edited, reordered, or
 * removed, and a standing attempt is not acted on here — that is the task's own
 * tab (`NAW-new-artifact.md` NAW-FR-LQAF). The group is **absent** where the
 * task holds no record, which is not the same thing as a statistic that was
 * never captured and carries none of its wording.
 */
function PublicationGroup({
  taskId,
  publication,
}: {
  taskId: string;
  publication: TaskPublicationView | null;
}) {
  const current = publication?.current ?? null;
  if (!current) return null;
  // The history is newest first, so the current record is its head. An
  // update appends a record that keeps the marker of the one before it
  // (GHP-FR-WUJQ), so the marker does not tell the records apart.
  const earlier = (publication?.history ?? []).slice(1);
  const open = (url: string) =>
    void openPublicationIssue(taskId, url).catch((e) =>
      logWarn(["frontend"], "a publication issue could not be opened", {
        taskId,
        reason: String(e),
      }),
    );
  return (
    <>
      <div className="task-info__group t-ui-sm">Published to GitHub</div>
      <div className="task-info__subgroup t-ui-xs">Current</div>
      <PublicationEntry record={current} onOpen={open} />
      {earlier.length > 0 && (
        <>
          <div className="task-info__subgroup t-ui-xs">History</div>
          {earlier.map((record, index) => (
            <PublicationEntry
              key={`${record.marker}-${record.updatedAt ?? ""}-${index}`}
              record={record}
              onOpen={open}
            />
          ))}
        </>
      )}
    </>
  );
}

/**
 * DFI-FR-BZQN: one record — repository, issue, link, instant, the updated
 * instant where the record holds one, and marker.
 */
function PublicationEntry({
  record,
  onOpen,
}: {
  record: PublicationRecord;
  onOpen: (url: string) => void;
}) {
  const repository = `${record.repositoryOwner}/${record.repositoryName}`;
  return (
    <div className="task-info__publication">
      <button
        className="btn btn--ghost btn--sm task-info__publication-issue"
        onClick={() => onOpen(record.issueUrl)}
        title={record.issueUrl}
      >
        {`${repository} \u00b7 #${record.issueNumber}`}
      </button>
      <span className="t-ui-xs">{formatBoundary(record.publishedAt)}</span>
      {record.updatedAt && (
        <span className="t-ui-xs" data-testid="publication-record-updated">
          {`updated ${formatBoundary(record.updatedAt)}`}
        </span>
      )}
      {/* NAW-FR-QEZG: root or sub-issue, with the Type and milestone the record
          holds. A record written before the choice existed reads as a root issue. */}
      <span className="t-ui-xs" data-testid="publication-record-choice">
        {describePublicationChoice(record.choice)}
      </span>
      <span className="t-ui-xs">{`marker ${record.marker}`}</span>
    </div>
  );
}

/** DFI-FR-HSYB: what an unavailable figure reads as, in place of a number. */
export const NOT_CAPTURED = "not captured";

/** DFI-FR-HSYB: what the incomplete marker says, in words a reader hears. */
export const PARTIAL_RECORD = "the captured record for this figure is partial";

/**
 * DFI-FR-MODK: the six buckets and their total, in the fixed order every
 * reading of them uses.
 *
 * Fixed in the surface rather than derived from the payload, so two tasks read
 * the same way and **Refinement** is always first.
 */
const BUCKETS = [
  ["refinement", "Refinement"],
  ["authoring", "Authoring"],
  ["validationHandoffPublication", "Validation / hand-off / publication"],
  ["implementation", "Implementation"],
  ["reviews", "Reviews"],
  ["reconciliation", "Reconciliation"],
  ["total", "Total"],
] as const;

/** A duration, as an author reads one. Never rendered for an absent value. */
export function formatDuration(ms: number): string {
  const totalMinutes = Math.floor(ms / 60_000);
  const hours = Math.floor(totalMinutes / 60);
  const minutes = totalMinutes % 60;
  if (hours === 0 && totalMinutes === 0) {
    // Under a minute is still time that was spent, so it is stated in seconds
    // rather than rounded away to a zero the author would read as "none".
    return `${Math.floor(ms / 1000)}s`;
  }
  return hours === 0 ? `${minutes}m` : `${hours}h ${String(minutes).padStart(2, "0")}m`;
}

/** A count or a token figure, grouped so a six-figure number is readable. */
export function formatCount(value: number): string {
  // Grouped by hand rather than through `toLocaleString`, which picks its
  // separator from the host's locale data — a comma here, a narrow no-break
  // space there — and would make one task's figures read differently from
  // another's on a second machine.
  const digits = Math.trunc(Math.abs(value)).toString();
  let grouped = "";
  for (let index = 0; index < digits.length; index += 1) {
    const fromEnd = digits.length - index;
    if (index > 0 && fromEnd % 3 === 0) grouped += " ";
    grouped += digits[index];
  }
  return value < 0 ? `-${grouped}` : grouped;
}

/** DFI-FR-NTPG: the day the task's captured record begins on. */
export function formatBoundary(at: string): string {
  const date = new Date(at);
  if (Number.isNaN(date.getTime())) return at;
  return date.toLocaleDateString("en-GB", {
    day: "numeric",
    month: "short",
    year: "numeric",
  });
}

/**
 * DFI-FR-HSYB: one figure, rendered as what the read says it is.
 *
 * The row is always present. An unavailable figure states that it was not
 * captured; an incomplete one renders the value it has beside a marker whose
 * hover and accessible name say the record is partial.
 */
function Figure({
  measure,
  format,
  label,
}: {
  measure: Measure;
  format: (value: number) => string;
  label: string;
}) {
  if (measure.availability === "unavailable" || measure.value === null) {
    return (
      <span className="task-info__value task-info__value--absent">
        <span aria-label={`${label}, ${NOT_CAPTURED}`}>{NOT_CAPTURED}</span>
      </span>
    );
  }
  const text = format(measure.value);
  if (measure.availability === "incomplete") {
    return (
      <span className="task-info__value">
        <span aria-label={`${label}, ${text}, ${PARTIAL_RECORD}`}>{text}</span>{" "}
        <span
          className="task-info__partial"
          data-testid="task-info-partial"
          role="img"
          aria-label={PARTIAL_RECORD}
          title={PARTIAL_RECORD}
        >
          <Icon.AlertTriangle size={11} />
        </span>
      </span>
    );
  }
  return (
    <span className="task-info__value">
      <span aria-label={`${label}, ${text}`}>{text}</span>
    </span>
  );
}

/**
 * One labelled row of the body. Nothing in it is a control (DFI-FR-LTJA).
 * The change Information modal draws its rows with it too (OCW-FR-ZZCS).
 */
export function Row({
  label,
  measure,
  format,
  indent,
}: {
  label: string;
  measure: Measure;
  format: (value: number) => string;
  indent?: boolean;
}) {
  return (
    <div className={indent ? "task-info__row task-info__row--nested" : "task-info__row"}>
      <span className="task-info__label t-ui-sm">{label}</span>
      <Figure measure={measure} format={format} label={label} />
    </div>
  );
}

/** A bucket's input and output figures, each carrying its own availability. */
function TokenRow({ label, pair, indent }: { label: string; pair: TokenPair; indent?: boolean }) {
  return (
    <div className={indent ? "task-info__row task-info__row--nested" : "task-info__row"}>
      <span className="task-info__label t-ui-sm">{label}</span>
      <span className="task-info__pair">
        <Figure measure={pair.input} format={formatCount} label={`${label} input`} />
        <Figure measure={pair.output} format={formatCount} label={`${label} output`} />
      </span>
    </div>
  );
}

export function TaskInformationModal({
  taskId,
  taskName,
  returnFocus,
  onClose,
}: {
  taskId: string;
  taskName: string;
  /**
   * Where focus goes when the modal closes. Supplied rather than read from
   * `document.activeElement`, because the menu entry that opened it unmounts
   * with the menu and leaves nothing to hand focus back to.
   */
  returnFocus?: HTMLElement | null;
  onClose: () => void;
}) {
  const [statistics, setStatistics] = useState<TaskStatistics | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  // DFI-FR-BZQN: the publication group's own read, kept apart from the
  // statistics read because the two answer different questions and either may
  // be unavailable while the other is not.
  const [publication, setPublication] = useState<TaskPublicationView | null>(
    null,
  );
  const ref = useRef<HTMLDivElement>(null);

  const read = useCallback(async () => {
    try {
      setStatistics(await readTaskStatistics(taskId));
      setFailure(null);
    } catch (e) {
      // DFI-FR-CVAX: a failed read is stated as one, with a retry, and leaves
      // the previous figures standing rather than replacing them with zeros.
      // Reported to the session log as well as to the surface, on the same
      // terms the editing observer reports its own refusals: a read that keeps
      // failing is otherwise invisible to whoever has to diagnose it.
      logWarn(["frontend"], "a task's statistics could not be read", {
        taskId,
        reason: String(e),
      });
      setFailure(String(e));
    }
  }, [taskId]);

  // DFI-FR-BZQN: read when the modal opens and again on each
  // `"task publication changed"` naming this task. DFI-FR-KAVX: this surface
  // reads publication and never starts, retries, recovers, or abandons one.
  const readPublication = useCallback(async () => {
    try {
      setPublication(await getTaskPublication(taskId));
    } catch (e) {
      // A publication read that fails leaves the group absent rather than
      // taking the statistics down with it.
      logWarn(["frontend"], "a task's publication could not be read", {
        taskId,
        reason: String(e),
      });
    }
  }, [taskId]);

  useEffect(() => {
    void read();
    void readPublication();
  }, [read, readPublication]);

  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    onTaskPublicationChanged((payload) => {
      if (payload.taskId === taskId) void readPublication();
    })
      .then((off) => {
        if (cancelled) off();
        else unlisten = off;
      })
      .catch((e) =>
        logWarn(["frontend"], "a task's publication subscription was refused", {
          taskId,
          reason: String(e),
        }),
      );
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [taskId, readPublication]);

  // DFI-FR-ZGBU: re-read and redraw on each `"task statistics changed"` naming
  // this task, so a modal left open while an agent works follows the totals
  // rather than showing what was true when it opened. An event naming another
  // task is nothing to this modal.
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    onTaskStatisticsChanged((payload) => {
      if (payload.taskId === taskId) void read();
    })
      .then((off) => {
        if (cancelled) off();
        else unlisten = off;
      })
      // A subscription that cannot be established leaves the modal showing what
      // the one read returned rather than following the totals, which is a
      // smaller thing than a rejection nothing is awaiting: this surface is a
      // reading surface, and it must not take the window down to say so.
      .catch((e) =>
        logWarn(["frontend"], "a task's statistics subscription was refused", {
          taskId,
          reason: String(e),
        }),
      );
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [taskId, read]);

  // DFI-FR-EBIL: Escape and the backdrop dismiss it, and the modal takes and
  // traps focus while it is open. The hook reads `onClose` through a ref, so
  // Escape calls the current handler, not the one of the first render.
  useModalFocus(ref, onClose, { returnFocus });

  return (
    <div
      className="scrim"
      onClick={(e) => e.target === e.currentTarget && onClose()}
    >
      <div
        ref={ref}
        className="modal tasks-overlay task-info"
        role="dialog"
        aria-modal="true"
        aria-label={`Information for ${taskName}`}
      >
        <div className="modal__head">
          <div className="modal__title">{taskName}</div>
          <button
            className="btn btn--icon"
            aria-label="Close"
            onClick={onClose}
          >
            <Icon.X size={12} />
          </button>
        </div>
        <div className="modal__body task-info__body">
          {failure && (
            <div className="task-info__failure" role="alert">
              <span className="t-ui-sm">This change's statistics could not be read.</span>
              <button className="btn btn--ghost btn--sm" onClick={() => void read()}>
                Retry
              </button>
            </div>
          )}
          {statistics && (
            <>
              {/* DFI-FR-RQVE: the five counters and the conversation token
                  pair, in this order and no other. */}
              <Row label="Time spent editing" measure={statistics.editingTimeMs} format={formatDuration} />
              <Row label="AI interactions" measure={statistics.aiInteractions} format={formatCount} />
              <Row label="Change edits" measure={statistics.taskEdits} format={formatCount} />
              <Row label="Accepted proposals" measure={statistics.acceptedProposals} format={formatCount} />
              <Row label="Rejected proposals" measure={statistics.rejectedProposals} format={formatCount} />
              <div className="task-info__group t-ui-sm">Conversation tokens</div>
              <Row label="Input" measure={statistics.conversationTokens.input} format={formatCount} indent />
              <Row label="Output" measure={statistics.conversationTokens.output} format={formatCount} indent />

              <div className="task-info__group t-ui-sm">Agent time</div>
              {BUCKETS.map(([key, label]) => (
                <Row
                  key={`time-${key}`}
                  label={label}
                  measure={statistics.agentTimeMs[key]}
                  format={formatDuration}
                  indent
                />
              ))}

              <div className="task-info__group t-ui-sm">Agent-reported tokens</div>
              {BUCKETS.map(([key, label]) => (
                <TokenRow
                  key={`tokens-${key}`}
                  label={label}
                  pair={statistics.agentTokens[key]}
                  indent
                />
              ))}

              {/* DFI-FR-BZQN: the publication group, last of the four and
                  absent where the task holds no record — an absent group is
                  not an unavailable statistic (DFI-FR-TRXG). */}
              <PublicationGroup taskId={taskId} publication={publication} />

              {/* DFI-FR-NTPG: the instant the task's captured record begins
                  at, or that nothing has been captured for it. */}
              <div className="task-info__footer t-ui-xs">
                {statistics.boundaryAt
                  ? `Statistics cover activity captured since ${formatBoundary(statistics.boundaryAt)}.`
                  : "Nothing has been captured for this change yet."}
              </div>
            </>
          )}
        </div>
      </div>
    </div>
  );
}
