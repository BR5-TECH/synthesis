/**
 * How the versions of one conflict look (`CFP-conflict-panel.md` CFP-FR-YKPU ff.).
 * Each view gets the conflict and the plan, and calls one function when the author
 * takes a version. No view knows how a decision is saved.
 */
import { useEffect, useMemo, useState, type ReactNode } from "react";

import { readSynthesisConflictImage } from "../../api";
import { diffWords, type Segment } from "../../diff/wordDiff";
import type { Conflict, ConflictPlanEntry, ConflictUse, ConflictVersion } from "../../types";
import { Icon } from "../icons";
import {
  aroundPassage,
  dayWords,
  itemOf,
  linkEnds,
  linkOf,
  readable,
  shortName,
  standingWords,
  takeWords,
  timeWords,
  valueWords,
  viewOf,
  whoOf,
} from "./model";

export interface ViewProps {
  conflict: Conflict;
  plan: readonly ConflictPlanEntry[];
  agent: string | null;
  isBusy: boolean;
  onTake: (use: ConflictUse, text?: string) => void;
}

const versionsOf = (conflict: Conflict): readonly [use: "in_use" | "waiting", version: ConflictVersion][] => [
  ["in_use", conflict.inUse],
  ["waiting", conflict.waiting],
];

/** CFP-FR-JBAB: one version: who and when, the value, and its button. */
function VersionRow({
  who,
  sub,
  best = false,
  before = false,
  isLong = false,
  action,
  children,
}: {
  who: string;
  sub?: string;
  best?: boolean;
  before?: boolean;
  /** A text that needs more than the window. */
  isLong?: boolean;
  action?: ReactNode;
  children: ReactNode;
}) {
  return (
    <div className="cfl-version" role="listitem" data-best={best || undefined} data-before={before || undefined}>
      <div className="cfl-version__who">
        {who}
        {sub && <small>{sub}</small>}
      </div>
      <div className="cfl-version__value" data-long={isLong || undefined} tabIndex={isLong ? 0 : undefined}>
        {children}
      </div>
      {action}
    </div>
  );
}

function TakeButton({ label, best, isBusy, onClick, describedBy }: { label: string; best: boolean; isBusy: boolean; onClick: () => void; describedBy?: string }) {
  return (
    <button
      type="button"
      className={`btn btn--sm ${best ? "btn--primary" : "btn--default"}`}
      disabled={isBusy}
      aria-describedby={describedBy}
      onClick={onClick}
    >
      {label}
    </button>
  );
}

const subOf = (conflict: Conflict, version: ConflictVersion) =>
  [timeWords(version.at), standingWords(conflict, version)].filter(Boolean).join(", ");

/** The rows of the two versions, with a value for each. */
function VersionRows({
  conflict,
  plan,
  isBusy,
  onTake,
  agent,
  render,
  before,
  joined,
}: ViewProps & {
  render: (version: ConflictVersion) => ReactNode;
  before?: ReactNode;
  /** The text that the agent joined. */
  joined?: ReactNode;
}) {
  const best = conflict.suggestion?.use;
  return (
    <div className="cfl-versions" role="list" aria-label="Versions">
      {before !== undefined && before !== null && (
        <VersionRow who="Before" before>
          {before}
        </VersionRow>
      )}
      {versionsOf(conflict).map(([use, version]) => (
        <VersionRow
          key={use}
          who={version.you ? "You" : shortName(version.by)}
          sub={subOf(conflict, version)}
          best={best === use}
          isLong={isLongText(version.value)}
          action={<TakeButton label={takeWords(conflict, version, plan)} best={best === use} isBusy={isBusy} onClick={() => onTake(use)} />}
        >
          {render(version)}
        </VersionRow>
      ))}
      {joined && (
        <VersionRow
          who={conflict.piece.kind === "text" ? "Both" : "New"}
          sub={agent ? `written by ${agent}` : undefined}
          best
          isLong={isLongText(conflict.suggestion?.text)}
          action={
            <TakeButton
              label={conflict.piece.kind === "text" ? "Use both" : "Use this"}
              best
              isBusy={isBusy}
              onClick={() => onTake("text", conflict.suggestion?.text)}
            />
          }
        >
          {joined}
        </VersionRow>
      )}
    </div>
  );
}

const isLongText = (value: unknown) => typeof value === "string" && (value.length > 1500 || value.split("\n").length > 20);

const joinedText = (conflict: Conflict) => (conflict.suggestion?.use === "text" ? (conflict.suggestion.text ?? null) : null);

function ValueView(props: ViewProps) {
  const { conflict, plan } = props;
  return (
    <VersionRows
      {...props}
      before={conflict.before === null ? null : valueWords(conflict, conflict.before, plan)}
      render={(version) => valueWords(conflict, version.value, plan)}
      joined={joinedText(conflict)}
    />
  );
}

/** CFP-FR-DNUX: the dates on one line, with the nearest milestones around them. */
function DateView(props: ViewProps) {
  const { conflict, plan } = props;
  const item = itemOf(conflict, plan);
  const best = conflict.suggestion?.use;
  const marks = useMemo(() => {
    const day = (iso: unknown) => (typeof iso === "string" && /^\d{4}-\d{2}-\d{2}$/.test(iso) ? iso : null);
    const own = [
      { kind: "before", label: "Before", iso: day(conflict.before) },
      ...versionsOf(conflict).map(([use, version]) => ({ kind: use as string, label: whoOf(version) === "You" ? "You" : shortName(version.by), iso: day(version.value) })),
    ].filter((m): m is { kind: string; label: string; iso: string } => m.iso !== null);
    if (own.length === 0) return [];
    const first = own.map((m) => m.iso).sort()[0];
    const last = own.map((m) => m.iso).sort()[own.length - 1];
    const others = plan.filter((p) => p.kind === "milestone" && p.due && p.id !== item?.id);
    const earlier = others.filter((p) => (p.due as string) < first).sort((a, b) => (a.due! < b.due! ? 1 : -1))[0];
    const later = others.filter((p) => (p.due as string) > last).sort((a, b) => (a.due! > b.due! ? 1 : -1))[0];
    const around = [earlier, later].filter(Boolean).map((p) => ({ kind: "other", label: `${p.name} is due`, iso: p.due as string }));
    const time = (iso: string) => Date.parse(iso);
    // Marks that stand too near each other cannot be read, so the milestones around go
    // first. The rows below say the same dates.
    for (const all of [[...own, ...around], [...own, ...around.slice(-1)], own]) {
      const low = Math.min(...all.map((m) => time(m.iso)));
      const span = Math.max(...all.map((m) => time(m.iso))) - low;
      const placed = all.map((m) => ({ ...m, at: span === 0 ? 50 : ((time(m.iso) - low) / span) * 100 })).sort((x, y) => x.at - y.at);
      if (placed.length > 1 && placed.every((m, i) => i === 0 || m.at - placed[i - 1].at >= 20)) return placed;
    }
    return [];
  }, [conflict, plan, item?.id]);
  return (
    <>
      {marks.length > 0 && (
        <div className="cfl-dates" role="img" aria-label={marks.map((m) => `${m.label} ${dayWords(m.iso)}`).join(", ")}>
          <div className="cfl-dates__line">
            {marks.map((m) => (
              <span key={m.kind + m.iso} className="cfl-dates__mark" data-kind={m.kind} data-best={m.kind === best || undefined} style={{ left: `${m.at}%` }}>
                <b>{m.label}</b>
                <i />
                <span>{dayWords(m.iso, new Date(), "short")}</span>
              </span>
            ))}
          </div>
        </div>
      )}
      <ValueView {...props} />
    </>
  );
}

/** Two sides beside each other, each with its button. */
function Pair({ conflict, plan, isBusy, onTake, render }: ViewProps & { render: (version: ConflictVersion, use: "in_use" | "waiting") => ReactNode }) {
  const best = conflict.suggestion?.use;
  return (
    <div className="cfl-pair" role="list" aria-label="Versions">
      {versionsOf(conflict).map(([use, version]) => (
        <div key={use} className="cfl-pair__side" role="listitem" data-best={best === use || undefined}>
          <div className="cfl-pair__who">
            {version.you ? "You" : shortName(version.by)}
            <small>{subOf(conflict, version)}</small>
          </div>
          {render(version, use)}
          <TakeButton label={takeWords(conflict, version, plan)} best={best === use} isBusy={isBusy} onClick={() => onTake(use)} />
        </div>
      ))}
    </div>
  );
}

/** CFP-FR-CMQD: the parents of an item, and what stands beside it. */
export function branchOf(plan: readonly ConflictPlanEntry[], itemId: string, parentId: unknown): { id: string; name: string; level: number; isItem: boolean }[] {
  const byId = new Map(plan.map((p) => [p.id, p]));
  const parents: ConflictPlanEntry[] = [];
  let at = typeof parentId === "string" ? byId.get(parentId) : undefined;
  while (at && parents.length < 6 && !parents.includes(at)) {
    parents.unshift(at);
    at = at.parentId ? byId.get(at.parentId) : undefined;
  }
  const level = parents.length;
  const beside = plan.filter((p) => p.id !== itemId && level > 0 && p.parentId === parents[level - 1].id).slice(0, 2);
  const item = byId.get(itemId);
  return [
    ...parents.map((p, i) => ({ id: p.id, name: p.name, level: i, isItem: false })),
    ...beside.map((p) => ({ id: p.id, name: p.name, level, isItem: false })),
    { id: itemId, name: item?.name ?? itemId, level, isItem: true },
  ];
}

function TreeView(props: ViewProps) {
  const { conflict, plan } = props;
  const itemId = conflict.piece.key[1] ?? "";
  return (
    <Pair
      {...props}
      render={(version) => (
        <ul className="cfl-tree" aria-label={`In ${valueWords(conflict, version.value, plan)}`}>
          {branchOf(plan, itemId, version.value).map((row) => (
            <li key={row.id} data-item={row.isItem || undefined} style={{ paddingLeft: `${row.level * 16}px` }}>
              <span>{row.name}</span>
            </li>
          ))}
        </ul>
      )}
    />
  );
}

/** CFP-FR-UDKF: two links that cannot stay together. */
function LinksView(props: ViewProps) {
  const { plan } = props;
  return (
    <Pair
      {...props}
      render={(version) => {
        if (!linkOf(version.value)) return <p className="cfl-pair__none">No link</p>;
        const [from, to] = linkEnds({ inUse: version, waiting: version }, plan);
        return (
          <p className="cfl-link">
            <span>{from}</span>
            <Icon.ArrowRight size={14} />
            <span className="sr-only">comes before</span>
            <span>{to}</span>
          </p>
        );
      }}
    />
  );
}

/** What a side did with a thing that the other one removed. */
function presenceWords(conflict: Conflict, version: ConflictVersion): { line: string; more: string | null } {
  const who = version.you ? "You" : shortName(version.by);
  if (version.value === null) return { line: `${who} removed it`, more: null };
  const text = (value: unknown): string | null => {
    if (!value || typeof value !== "object") return null;
    const held = value as { text?: unknown; description?: unknown; body?: unknown };
    const found = held.text ?? held.description ?? held.body;
    return typeof found === "string" ? found : null;
  };
  const now = text(version.value);
  const was = text(conflict.before);
  if (!now || now === was) return { line: `${who} changed it`, more: null };
  const segments = was ? diffWords(was, now)?.new.filter((s) => s.changed && s.text.trim().length > 2) : null;
  const shown = readable(segments && segments.length > 0 ? segments.map((s) => s.text.trim()).join(" … ") : now);
  const cut = shown.length > 180 ? `${shown.slice(0, 180)}…` : shown;
  return { line: was ? `${who} changed its text` : `${who} wrote its text`, more: `“${cut.replace(/\s+/g, " ")}”` };
}

function PresenceView(props: ViewProps) {
  return (
    <VersionRows
      {...props}
      render={(version) => {
        const { line, more } = presenceWords(props.conflict, version);
        const count = belowOf(version.value);
        return (
          <>
            {line}
            {more && <small>{more}</small>}
            {count > 0 && <small>{count === 1 ? "With 1 item below it" : `With ${count} items below it`}</small>}
          </>
        );
      }}
    />
  );
}

/** CFP-FR-PIPB: how many items of the plan go and come with this one. */
const belowOf = (value: unknown): number => {
  const below = (value as { below?: unknown } | null)?.below;
  return Array.isArray(below) ? below.length : 0;
};

/** CFP-FR-VFJH: a text with the words that differ from the version before. */
function MarkedText({ text, before }: { text: string; before: string | null }) {
  const parts = useMemo<Segment[]>(() => {
    const now = readable(text);
    if (before === null || before.trim() === "") return [{ text: now, changed: false }];
    return diffWords(readable(before), now)?.new ?? [{ text: now, changed: false }];
  }, [text, before]);
  if (text.trim() === "") return <em className="cfl-text__none">This passage was removed</em>;
  return (
    <span className="cfl-text">
      {parts.map((part, i) => (part.changed ? <ins key={i}>{part.text}</ins> : <span key={i}>{part.text}</span>))}
    </span>
  );
}

const asText = (value: unknown): string => (typeof value === "string" ? value : value === null || value === undefined ? "" : String(value));

function TextView(props: ViewProps) {
  const { conflict } = props;
  const before = typeof conflict.before === "string" ? conflict.before : null;
  const { above, below } = aroundPassage(conflict);
  const joined = joinedText(conflict);
  return (
    <>
      {above && <p className="cfl-around">{above}</p>}
      <VersionRows
        {...props}
        before={before?.trim() ? <span className="cfl-text">{readable(before)}</span> : null}
        render={(version) => <MarkedText text={asText(version.value)} before={before} />}
        joined={joined !== null ? <MarkedText text={joined} before={null} /> : undefined}
      />
      {below && <p className="cfl-around">{below}</p>}
    </>
  );
}

function ConflictImage({ id, side, label, blob }: { id: string; side: "in_use" | "waiting"; label: string; blob: string }) {
  const [state, setState] = useState<{ url: string | null; failed: boolean }>({ url: null, failed: false });
  useEffect(() => {
    let live = true;
    setState({ url: null, failed: false });
    readSynthesisConflictImage(id, side).then(
      (url) => live && setState({ url, failed: false }),
      () => live && setState({ url: null, failed: true }),
    );
    return () => {
      live = false;
    };
    // CFR-FR-IERM: a new picture in use is another one than the author sees.
  }, [id, side, blob]);
  if (state.failed) return <p className="cfl-pair__none">The picture could not be read.</p>;
  return <div className="cfl-image">{state.url && <img src={state.url} alt={label} />}</div>;
}

function ImageView(props: ViewProps) {
  const { conflict } = props;
  return (
    <Pair
      {...props}
      render={(version, use) =>
        version.value === null ? (
          <p className="cfl-pair__none">Removed</p>
        ) : (
          <ConflictImage id={conflict.id} side={use} blob={String((version.value as { blob?: unknown }).blob ?? "")} label={`The picture of ${whoOf(version) === "You" ? "you" : version.by}`} />
        )
      }
    />
  );
}

/** The lines of a file that the other version does not have. */
function ownLines(text: string, other: string): string[] {
  const theirs = new Set(other.split("\n"));
  return text.split("\n").filter((line) => line.trim() !== "" && !theirs.has(line));
}

/** CFP-FR-ULSH: any other file. */
function FallbackView(props: ViewProps) {
  const { conflict } = props;
  const textOf = (value: unknown) => (value as { text?: unknown } | null)?.text;
  const [a, b] = [textOf(conflict.inUse.value), textOf(conflict.waiting.value)];
  const render = (version: ConflictVersion) => {
    if (version.value === null) return "Not there";
    const own = textOf(version.value);
    if (typeof own !== "string") {
      const size = (version.value as { size?: number } | null)?.size;
      if (typeof size === "number") return `A file of ${size.toLocaleString("en-GB")} bytes`;
      return valueWords(conflict, version.value, props.plan);
    }
    const lines = ownLines(own, asText(version === conflict.inUse ? b : a));
    return (
      <>
        <code className="cfl-lines">{lines.slice(0, 6).join("\n") || "Only the order or the empty lines differ"}</code>
        {lines.length > 6 && <small>{lines.length - 6} more lines differ</small>}
      </>
    );
  };
  return <VersionRows {...props} render={render} />;
}

/** CFP-FR-USVT: edits of a task that is implemented already. */
function EditsView({ conflict, isBusy, onTake, onNewTask }: ViewProps & { onNewTask?: () => void }) {
  const before = typeof conflict.before === "string" ? conflict.before : null;
  const who = conflict.waiting.you ? "You" : shortName(conflict.waiting.by);
  // CFP-FR-WJFO: the accent marks what the agent suggested, and nothing else.
  const keepsEdits = conflict.suggestion?.use === "waiting";
  return (
    <div className="cfl-versions" role="list" aria-label="What can happen with the edits">
      <VersionRow who={who} sub={subOf(conflict, conflict.waiting)}>
        <MarkedText text={changedLines(asText(conflict.waiting.value), before ?? "")} before={before} />
      </VersionRow>
      {onNewTask && (
        <VersionRow who="" best={keepsEdits} action={<TakeButton label="Make a new task" best={keepsEdits} isBusy={isBusy} onClick={onNewTask} />}>
          Keep the edits as a new task
          <small>The new task has the edited text. The implemented one stays as it was built.</small>
        </VersionRow>
      )}
      <VersionRow who="" action={<TakeButton label="Remove the edits" best={false} isBusy={isBusy} onClick={() => onTake("in_use")} />}>
        Only the implemented text stays
      </VersionRow>
    </div>
  );
}

const changedLines = (text: string, before: string): string => ownLines(text, before).slice(0, 8).join("\n") || text;

/** CFP-FR-YKPU: the table of the views. */
export function ConflictBody(props: ViewProps & { onNewTask?: () => void }) {
  switch (viewOf(props.conflict)) {
    case "value":
      return <ValueView {...props} />;
    case "date":
      return <DateView {...props} />;
    case "tree":
      return <TreeView {...props} />;
    case "links":
      return <LinksView {...props} />;
    case "presence":
      return <PresenceView {...props} />;
    case "text":
      return <TextView {...props} />;
    case "image":
      return <ImageView {...props} />;
    case "edits":
      return <EditsView {...props} />;
    default:
      return <FallbackView {...props} />;
  }
}
