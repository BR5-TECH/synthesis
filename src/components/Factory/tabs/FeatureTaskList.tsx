/**
 * The list column of the task tab (`CRA-task-approval.md`
 * CRA-FR-OHWR through CRA-FR-XXEZ): one row for each task of the feature,
 * the edge diagram with its proposed edges, **Accept edges**, and **Add edge…**
 * with the preview of its effect before the author confirms it.
 */
import { useEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";

import * as api from "../../../api";
import { logInfo, logWarn } from "../../../logging";
import { factoryErrorCode } from "../../../state/factoryErrors";
import type { FactoryItem, QueuePreview } from "../../../types";
import { badgeClass, countLine, taskBadge, NOT_IN_PLAN_MARK, unpublishedRowId } from "./featureTasksModel";
import { EdgeDiagram } from "./EdgeDiagram";
import type { Edge, Overlap, ProposedEdge } from "./tabModel";

export interface FeatureTaskListProps {
  head: { cite: string; name: string };
  tasks: readonly FactoryItem[];
  labels: ReadonlyMap<string, string>;
  titles: ReadonlyMap<string, string>;
  /** CRA-FR-RCBB: the tasks of the feature that are not in the plan, with their names. */
  unpublished: readonly { taskId: string; title: string; after: string[] }[];
  /** CRA-FR-RFPI: the button that opens the create dialog, or null where each task is in the plan. */
  create: { label: string; onOpen: (button: HTMLButtonElement) => void } | null;
  /** CRA-FR-IOHG: open the Go window on the feature, or null where nothing waits for a Go. */
  onGo: (() => void) | null;
  selectedId: string | null;
  edges: readonly Edge[];
  proposed: readonly ProposedEdge[];
  overlaps: readonly Overlap[];
  busy: boolean;
  /** FOR-FR-UTFO: the plan revision of now. */
  planRevision: string;
  /** CRA-FR-XXEZ: the stale plan line of the last edge decision, if any. */
  notice: string | null;
  onSelect: (id: string) => void;
  /** CRA-FR-WGYA / CRA-FR-NZCT / CRA-FR-TENW: apply edges to the plan. */
  onApply: (edges: Edge[], what: "accept" | "accept_all" | "add", revision?: string) => void;
  onKeyDown: (e: KeyboardEvent) => void;
  /** CRA-FR-GXCS: the coverage card of the feature. */
  coverage?: ReactNode;
}

/** CRA-FR-TENW: the Add edge… form, with its preview. */
function AddEdge({
  tasks,
  labels,
  busy,
  planRevision,
  onApply,
  onClose,
}: {
  tasks: readonly FactoryItem[];
  labels: ReadonlyMap<string, string>;
  busy: boolean;
  planRevision: string;
  onApply: (edge: Edge, revision: string) => void;
  onClose: () => void;
}) {
  const [from, setFrom] = useState(tasks[0]?.itemId ?? "");
  const [to, setTo] = useState(tasks[1]?.itemId ?? "");
  const [preview, setPreview] = useState<QueuePreview | null>(null);
  // FOR-FR-UTFO: the revision that the preview was made against. Confirm sends it.
  const [previewRevision, setPreviewRevision] = useState(planRevision);
  const [error, setError] = useState<string | null>(null);
  // CRA-FR-TENW: a preview of an older plan does not show the effect of Confirm, so it goes.
  const [seenRevision, setSeenRevision] = useState(planRevision);
  if (seenRevision !== planRevision) {
    setSeenRevision(planRevision);
    if (preview && previewRevision !== planRevision) setPreview(null);
  }
  const ids = new Set(tasks.map((t) => t.itemId));
  const label = (id: string) => labels.get(id) ?? id;
  const ask = async () => {
    const revision = planRevision;
    setError(null);
    try {
      const answer = await api.previewQueueChange([{ kind: "add_edge", from, to }]);
      setPreview(answer);
      setPreviewRevision(revision);
    } catch (e) {
      logWarn(["frontend"], "edge preview refused", { from, to, code: factoryErrorCode(e) });
      setError("The plan refused this edge. It can make a cycle.");
    }
  };
  const remaining = (preview?.overlaps ?? []).filter(
    (o) => ids.has(o.items[0]) && ids.has(o.items[1]) && !(o.items.includes(from) && o.items.includes(to)),
  );
  return (
    <div className="fac-tasks__add" data-testid="cra-add-edge">
      <div className="fac-tasks__add-row">
        <select className="input input--sm" aria-label="Blocking task" value={from} onChange={(e) => (setFrom(e.target.value), setPreview(null))}>
          {tasks.map((t) => (
            <option key={t.itemId} value={t.itemId}>
              {label(t.itemId)}
            </option>
          ))}
        </select>
        <span aria-hidden="true">→</span>
        <select className="input input--sm" aria-label="Blocked task" value={to} onChange={(e) => (setTo(e.target.value), setPreview(null))}>
          {tasks.map((t) => (
            <option key={t.itemId} value={t.itemId}>
              {label(t.itemId)}
            </option>
          ))}
        </select>
        <button type="button" className="btn btn--sm" disabled={busy || from === to} onClick={() => void ask()}>
          Preview
        </button>
      </div>
      {error && <p className="fac-tasks__notice" role="alert">{error}</p>}
      {preview && (
        <div className="fac-tasks__preview" data-testid="cra-edge-preview">
          <p className="fac-tasks__preview-line">
            New order: {preview.order.filter((id) => ids.has(id)).map(label).join(", ")}
          </p>
          {remaining.length === 0 ? (
            <p className="fac-tasks__preview-line">No overlap remains.</p>
          ) : (
            remaining.map((o) => (
              <p key={`${o.items[0]}:${o.items[1]}`} className="fac-tasks__preview-line fac-tasks__preview-line--warn">
                Overlap remains: {label(o.items[0])} and {label(o.items[1])} both change {o.paths.join(", ")}.
              </p>
            ))
          )}
        </div>
      )}
      <div className="fac-tasks__add-row">
        <button type="button" className="btn btn--ghost btn--sm" onClick={onClose}>
          Cancel
        </button>
        <button type="button" className="btn btn--primary btn--sm" disabled={busy || !preview} onClick={() => onApply({ from, to }, previewRevision)}>
          Confirm
        </button>
      </div>
    </div>
  );
}

export function FeatureTaskList({
  head,
  tasks,
  labels,
  titles,
  unpublished,
  create,
  onGo,
  selectedId,
  edges,
  proposed,
  overlaps,
  busy,
  planRevision,
  notice,
  onSelect,
  onApply,
  onKeyDown,
  coverage,
}: FeatureTaskListProps) {
  const [adding, setAdding] = useState(false);
  // CRA-FR-TSGD: a row that an open selects can be out of view in a long list.
  // The tasks can arrive after the unpublished rows, and they push the row down.
  const loaded = tasks.length > 0;
  const rows = useRef<HTMLUListElement>(null);
  useEffect(() => {
    rows.current?.querySelector('[aria-selected="true"]')?.scrollIntoView?.({ block: "nearest" });
  }, [selectedId, loaded]);
  const label = (id: string) => labels.get(id) ?? id;
  const overlapOf = (id: string) => overlaps.filter((o) => o.a === id || o.b === id).map((o) => (o.a === id ? o.b : o.a));
  return (
    <aside className="fac-tasks__list" aria-label="Tasks" onKeyDown={onKeyDown}>
      <div className="fac-tasks__list-head">
        <p className="t-eyebrow fac-tasks__feature">
          {head.cite} {head.name}
        </p>
        <p className="fac-tasks__count" data-testid="cra-count">
          {countLine(tasks, unpublished.length)}
        </p>
      </div>
      <ul ref={rows} className="fac-tasks__rows" role="listbox" aria-label="Tasks of the feature">
        {tasks.map((task) => {
          const badge = taskBadge(task);
          const others = overlapOf(task.itemId);
          return (
            <li key={task.itemId}>
              <button
                type="button"
                role="option"
                aria-selected={task.itemId === selectedId}
                className="fac-tasks__row"
                data-testid={`cra-row-${task.itemId}`}
                onClick={() => onSelect(task.itemId)}
              >
                <span className="fac-tasks__row-head">
                  <span className={badgeClass(badge)}>{badge}</span>
                  <span className="fac-tasks__task">{label(task.itemId)}</span>
                  {others.map((o) => (
                    <span key={o} className="badge badge--warn">
                      overlap {label(o)}
                    </span>
                  ))}
                </span>
                <span className="fac-tasks__row-title">{titles.get(task.itemId) ?? task.itemId}</span>
              </button>
            </li>
          );
        })}
        {unpublished.map((cr) => {
          const rowId = unpublishedRowId(cr.taskId);
          return (
            <li key={rowId}>
              <button
                type="button"
                role="option"
                aria-selected={rowId === selectedId}
                className="fac-tasks__row"
                data-testid={`cra-row-${rowId}`}
                onClick={() => onSelect(rowId)}
              >
                <span className="fac-tasks__row-head">
                  <span className="badge badge--warn">{NOT_IN_PLAN_MARK}</span>
                </span>
                <span className="fac-tasks__row-title">{cr.title}</span>
                {cr.after.length > 0 && <span className="fac-tasks__row-after">after {cr.after.join(", ")}</span>}
              </button>
            </li>
          );
        })}
      </ul>
      {create && (
        <button
          type="button"
          className="btn btn--sm fac-tasks__create"
          onClick={(e) => create.onOpen(e.currentTarget)}
          data-testid="cra-create"
        >
          {create.label}
        </button>
      )}
      {/* CRA-FR-IOHG: approve, create, and start in one step. */}
      {onGo && (
        <button type="button" className="btn btn--primary btn--sm fac-tasks__create" onClick={onGo} data-testid="cra-go">
          Go…
        </button>
      )}
      {coverage}
      <section className="fac-tasks__edges" aria-label="Dependency edges">
        <p className="t-eyebrow">Dependency edges{proposed.length > 0 ? " · proposed" : ""}</p>
        <EdgeDiagram
          nodes={tasks.map((t) => ({ id: t.itemId, label: label(t.itemId) }))}
          edges={edges}
          proposed={proposed}
          overlaps={overlaps}
          selectedId={selectedId}
          busy={busy}
          onSelect={onSelect}
          onAccept={(edge) => onApply([edge], "accept")}
        />
        {notice && (
          <p className="fac-tasks__notice" role="status" data-testid="cra-edge-notice">
            {notice}
          </p>
        )}
        <div className="fac-tasks__edge-actions">
          <button
            type="button"
            className="btn btn--sm"
            disabled={busy || proposed.length === 0}
            onClick={() => onApply(proposed.map((e) => ({ from: e.from, to: e.to })), "accept_all")}
          >
            Accept edges
          </button>
          <button
            type="button"
            className="btn btn--ghost btn--sm"
            disabled={tasks.length < 2}
            aria-expanded={adding}
            onClick={() => {
              logInfo(["frontend"], "add edge form opened", {});
              setAdding((v) => !v);
            }}
          >
            Add edge…
          </button>
        </div>
        {adding && (
          <AddEdge
            tasks={tasks}
            labels={labels}
            busy={busy}
            planRevision={planRevision}
            onApply={(edge, revision) => {
              setAdding(false);
              onApply([edge], "add", revision);
            }}
            onClose={() => setAdding(false)}
          />
        )}
      </section>
    </aside>
  );
}
