/**
 * MPV-FR-FLED .. MPV-FR-EDMK: the editors of the fields of a row. Each field
 * shows its value, an **Edit** control, and, where it differs from the value of
 * the agent, its **Edited** mark and **Revert**. A field edit commits on
 * **Enter** or when the focus leaves the field. **Escape** cancels it and does
 * not close the sheet (MPV-FR-KBCM).
 */
import { useEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";

import { isImeComposing } from "../../imeComposition";
import type { MapPlanRow, PlanCatalog, RowEdits } from "../../types";
import { editableFields, nowValue, type EditField } from "../../state/mapPlan/edits";
import { rowTitle } from "../../state/mapPlan/derive";
import { ticketChanges, ticketOf } from "../../state/mapPlan/ticket";
import { ChangeValue, Value } from "./Fields";
import { EditedMark, useEdit, type EditContextValue } from "./editContext";
import { plainValue } from "./words";

export const FIELD_LABEL: Readonly<Record<EditField, string>> = {
  title: "Title",
  body: "Body",
  type: "Type",
  milestone: "Milestone",
  parent: "Parent",
  labels: "Labels",
  status: "Status",
  close: "State",
  name: "Name",
  prompt: "Prompt",
};

/** The words that name the row in the accessible name of a control. */
function rowName(row: MapPlanRow): string {
  if (row.kind === "modify_issue") return `#${row.fields.number}`;
  return row.kind === "new_draft" ? "new task" : ticketOf(row) ? `#${ticketOf(row)!.number}` : "new issue";
}

const changeOf = (row: MapPlanRow, field: string) =>
  row.kind === "modify_issue" ? row.fields.changes.find((c) => c.field === field) : undefined;

/** The value of a field of the row as it would be, as text for a picker, or "" for none. */
function pickerValue(ctx: EditContextValue, row: MapPlanRow, field: EditField): string {
  if (row.kind === "create_issue") {
    const f = row.fields;
    switch (field) {
      case "title":
        return f.title;
      case "type":
        return f.type ?? "";
      case "milestone":
        return f.milestone ? String(f.milestone.number) : "";
      case "parent":
        return f.parent ? ("issue" in f.parent ? `issue:${f.parent.issue}` : `row:${f.parent.row}`) : "";
      default:
        return "";
    }
  }
  if (row.kind === "new_draft") return field === "name" ? row.fields.name : row.fields.body;
  if (row.kind !== "modify_issue") return "";
  const change = changeOf(row, field);
  const value = change ? change.after : nowValue(ctx.base, field);
  switch (field) {
    case "title":
      return typeof value === "string" ? value : row.fields.title;
    case "type":
    case "status":
      return typeof value === "string" ? value : "";
    case "milestone":
      return value && typeof value === "object" && "number" in value ? String((value as { number: number }).number) : "";
    case "parent": {
      if (!value || typeof value !== "object") return "";
      const v = value as { issue?: number; number?: number; row?: string };
      return v.row ? `row:${v.row}` : `issue:${v.issue ?? v.number}`;
    }
    case "close":
      return change ? (change.reason === "not_planned" ? "not_planned" : "completed") : "none";
    default:
      return "";
  }
}

/** The value of a field as it shows next to its Edit control. */
function ValueView({ ctx, row, field }: { ctx: EditContextValue; row: MapPlanRow; field: EditField }) {
  if (row.kind === "modify_issue") {
    const change = changeOf(row, field === "close" ? "close" : field);
    if (change) return <ChangeValue proposal={ctx.proposal} change={change} />;
    const now = nowValue(ctx.base, field);
    return (
      <span className="pp-muted">
        {now === undefined ? "no change" : `${plainValue(now, field === "close" ? "open" : "none")}, no change`}
      </span>
    );
  }
  if (row.kind === "new_draft") return <span>{row.fields.name}</span>;
  if (row.kind !== "create_issue") return null;
  // MPV-FR-XUMS: a changed field of a ticket shows its old value too.
  const ticketChange = ticketChanges(row).find((c) => c.field === field);
  if (ticketChange) return <ChangeValue proposal={ctx.proposal} change={ticketChange} />;
  const f = row.fields;
  switch (field) {
    case "title":
      return <span>{f.title}</span>;
    case "type":
      return f.type ? <Value tone="new">{f.type}</Value> : <span className="pp-muted">none</span>;
    case "milestone": {
      const named = f.milestoneRow ? ctx.proposal.rows.find((r) => r.key === f.milestoneRow) : undefined;
      const text = f.milestone?.title ?? (named ? rowTitle(named) : f.milestoneRow ? "a new milestone" : null);
      return text ? <Value tone="new" mono>{text}</Value> : <span className="pp-muted">none</span>;
    }
    case "parent": {
      if (!f.parent) return <span className="pp-muted">none</span>;
      const text =
        "issue" in f.parent
          ? `#${f.parent.issue}`
          : (() => {
              const key = f.parent.row;
              const named = ctx.proposal.rows.find((r) => r.key === key);
              return named ? rowTitle(named) : "a new issue";
            })();
      return <Value tone="new" mono>{text}</Value>;
    }
    case "labels":
      return f.labels.length > 0 ? (
        <>
          {f.labels.map((name) => (
            <Value key={name} tone="new">
              + {name}
            </Value>
          ))}
        </>
      ) : (
        <span className="pp-muted">none</span>
      );
    default:
      return null;
  }
}

interface Option {
  value: string;
  label: string;
}

/** Whether the chain of parents of a plan issue reaches `target`, the issue itself too. */
function issueReaches(catalog: PlanCatalog, start: number, target: number): boolean {
  let cursor: number | null | undefined = start;
  for (let step = 0; step <= catalog.issues.length && cursor != null; step += 1) {
    if (cursor === target) return true;
    cursor = catalog.issues.find((i) => i.number === cursor)?.parent;
  }
  return false;
}

/** Whether the chain of parents of a new-issue row ends at the plan issue `target`. */
function rowReaches(rows: MapPlanRow[], catalog: PlanCatalog, row: MapPlanRow, target: number): boolean {
  let cursor: MapPlanRow | undefined = row;
  for (let step = 0; step <= rows.length && cursor?.kind === "create_issue"; step += 1) {
    const parent: { issue: number } | { row: string } | undefined = cursor.fields.parent;
    if (!parent) return false;
    if ("issue" in parent) return issueReaches(catalog, parent.issue, target);
    const key: string = parent.row;
    cursor = rows.find((r) => r.key === key);
  }
  return false;
}

/** MPV-FR-PCKR: the choices of a picker, from the plan catalog and the rows of the proposal. */
function optionsOf(ctx: EditContextValue, row: MapPlanRow, field: EditField, catalog: PlanCatalog): Option[] {
  switch (field) {
    case "type": {
      // The GDP write cannot remove a Type, so a changed issue has no `none` choice (MPR-FR-EDVL).
      const types = catalog.types.map((t) => ({ value: t, label: t }));
      return row.kind === "modify_issue" ? types : [{ value: "", label: "none" }, ...types];
    }
    case "milestone":
      return [
        { value: "", label: "none" },
        ...catalog.milestones.map((m) => ({ value: String(m.number), label: m.title })),
      ];
    case "status":
      return catalog.statuses.map((s) => ({ value: s, label: s }));
    case "close":
      return [
        { value: "none", label: "open" },
        { value: "completed", label: "closed as completed" },
        { value: "not_planned", label: "closed as not planned" },
      ];
    case "parent": {
      const own = row.kind === "modify_issue" ? row.fields.number : null;
      const at = ctx.proposal.rows.findIndex((r) => r.key === row.key);
      const earlier = ctx.proposal.rows
        .slice(0, Math.max(0, at))
        .filter((r) => r.kind === "create_issue")
        .filter((r) => own === null || !rowReaches(ctx.proposal.rows, catalog, r, own))
        .map((r) => ({ value: `row:${r.key}`, label: `new: ${rowTitle(r)}` }));
      return [
        { value: "", label: "none" },
        ...catalog.issues
          .filter((i) => own === null || !issueReaches(catalog, i.number, own))
          .map((i) => ({ value: `issue:${i.number}`, label: `#${i.number} ${i.title}` })),
        ...earlier,
      ];
    }
    default:
      return [];
  }
}

/** The patch of the edits that a picker value stands for. */
function patchOf(row: MapPlanRow, field: EditField, value: string, catalog: PlanCatalog | null | undefined): RowEdits {
  switch (field) {
    case "title":
      return { title: value };
    case "name":
      return { name: value };
    case "type":
      return { type: value === "" ? null : value };
    case "status":
      return { status: value };
    case "close":
      return { close: value as "none" | "completed" | "not_planned" };
    case "milestone": {
      const found = catalog?.milestones.find((m) => String(m.number) === value);
      return { milestone: found ? { number: found.number, title: found.title } : null };
    }
    case "parent":
      return {
        parent: value === "" ? null : value.startsWith("row:") ? { row: value.slice(4) } : { issue: Number(value.slice(6)) },
      };
    default:
      return row.kind === "create_issue" ? {} : {};
  }
}

/** The key handling that every editor shares: Enter commits, Escape cancels. */
function keyHandler(commit: () => void, cancel: () => void, multiline = false) {
  return (e: KeyboardEvent) => {
    if (isImeComposing(e)) return;
    if (e.key === "Escape") {
      // MPV-FR-KBCM: Escape cancels this edit and does not close the sheet.
      e.preventDefault();
      e.stopPropagation();
      cancel();
    } else if (e.key === "Enter" && !multiline) {
      e.preventDefault();
      e.stopPropagation();
      commit();
    }
  };
}

/** One editor. `done` closes it; `restore` tells whether the focus goes back to the Edit control. */
function Editor({
  ctx,
  row,
  field,
  done,
}: {
  ctx: EditContextValue;
  row: MapPlanRow;
  field: EditField;
  done: (restoreFocus: boolean) => void;
}) {
  const label = `${FIELD_LABEL[field]} of ${rowName(row)}`;
  const closed = useRef(false);
  const initial = pickerValue(ctx, row, field);
  const [value, setValue] = useState(initial);
  // The value of the issue can arrive after the editor opened. It fills the
  // field only while the author has not typed (no remount, so no text is lost).
  const dirty = useRef(false);
  useEffect(() => {
    if (!dirty.current) setValue(initial);
  }, [initial]);
  const [problem, setProblem] = useState<string | null>(null);
  const ref = useRef<HTMLInputElement & HTMLSelectElement>(null);
  useEffect(() => ref.current?.focus(), []);
  const setEdit = (patch: RowEdits) => ctx.store.setEdit(ctx.discussionId, ctx.proposalId, ctx.agentRow.key, field, patch);
  const finish = (restore: boolean) => {
    closed.current = true;
    done(restore);
  };
  const cancel = () => {
    if (!closed.current) finish(true);
  };
  const commit = (restore: boolean) => {
    if (closed.current) return;
    if ((field === "title" || field === "name") && value.trim() === "") {
      // MPV-FR-PCKR: an empty title keeps the old value.
      if (restore) {
        setProblem(field === "title" ? "The title cannot be empty." : "The name cannot be empty.");
        return;
      }
      finish(false);
      return;
    }
    const keep = row.kind === "modify_issue" && field === "type" && value === "";
    if (value !== initial && !keep) setEdit(patchOf(row, field, value, ctx.catalog));
    finish(restore);
  };
  if (field === "title" || field === "name") {
    return (
      <div className="pp-edit">
        <input
          ref={ref}
          className="pp-input"
          type="text"
          aria-label={`Edit ${label}`}
          aria-invalid={problem !== null}
          value={value}
          onChange={(e) => {
            dirty.current = true;
            setValue(e.target.value);
            setProblem(null);
          }}
          onKeyDown={keyHandler(() => commit(true), cancel)}
          onBlur={() => commit(false)}
        />
        {problem && (
          <span className="pp-err pp-edit__err" role="alert">
            {problem}
          </span>
        )}
      </div>
    );
  }
  if (field === "labels") return <LabelsEditor ctx={ctx} row={row} label={label} done={finish} />;
  const options = ctx.catalog ? optionsOf(ctx, row, field, ctx.catalog) : [];
  return (
    <select
      ref={ref}
      className="pp-input"
      aria-label={`Edit ${label}`}
      value={value}
      onChange={(e) => {
        dirty.current = true;
        setValue(e.target.value);
      }}
      onKeyDown={keyHandler(() => commit(true), cancel)}
      onBlur={() => commit(false)}
    >
      {!options.some((o) => o.value === value) &&
        (value === "" && row.kind === "modify_issue" && field === "type" ? (
          <option value="" disabled>
            Choose a Type
          </option>
        ) : (
          <option value={value}>{value === "" ? "none" : value}</option>
        ))}
      {options.map((o) => (
        <option key={o.value} value={o.value}>
          {o.label}
        </option>
      ))}
    </select>
  );
}

/** MPV-FR-PCKR: labels are chosen from the labels of the repository. A changed issue has two lists. */
function LabelsEditor({
  ctx,
  row,
  label,
  done,
}: {
  ctx: EditContextValue;
  row: MapPlanRow;
  label: string;
  done: (restoreFocus: boolean) => void;
}) {
  const known = ctx.catalog?.labels ?? [];
  const change = changeOf(row, "labels");
  const [add, setAdd] = useState<string[]>(row.kind === "create_issue" ? row.fields.labels : (change?.added ?? []));
  const [remove, setRemove] = useState<string[]>(change?.removed ?? []);
  const box = useRef<HTMLDivElement>(null);
  const closed = useRef(false);
  useEffect(() => box.current?.querySelector<HTMLElement>("input")?.focus(), []);
  const commit = (restore: boolean) => {
    if (closed.current) return;
    closed.current = true;
    ctx.store.setEdit(
      ctx.discussionId,
      ctx.proposalId,
      ctx.agentRow.key,
      "labels",
      row.kind === "create_issue" ? { labels: add } : { labelsAdd: add, labelsRemove: remove },
    );
    done(restore);
  };
  const cancel = () => {
    if (closed.current) return;
    closed.current = true;
    done(true);
  };
  const toggle = (list: string[], set: (next: string[]) => void, name: string) =>
    set(list.includes(name) ? list.filter((n) => n !== name) : [...list, name]);
  const group = (title: string, list: string[], set: (next: string[]) => void) => (
    <fieldset className="pp-labels">
      <legend>{title}</legend>
      {known.map((name) => (
        <label key={name} className="pp-labels__item">
          <input type="checkbox" checked={list.some((n) => n.toLowerCase() === name.toLowerCase())} onChange={() => toggle(list, set, name)} />
          {name}
        </label>
      ))}
    </fieldset>
  );
  return (
    <div
      ref={box}
      className="pp-edit pp-edit--labels"
      role="group"
      aria-label={`Edit ${label}`}
      onKeyDown={keyHandler(() => commit(true), cancel)}
      onBlur={(e) => {
        if (!box.current?.contains(e.relatedTarget as Node | null)) commit(false);
      }}
    >
      {row.kind === "create_issue" ? group("Labels", add, setAdd) : (
        <>
          {group("Labels to add", add, setAdd)}
          {group("Labels to remove", remove, setRemove)}
        </>
      )}
    </div>
  );
}

/** The fields that the row shows in the grid now: the ones the row sets or changes. */
function shownFields(row: MapPlanRow): EditField[] {
  if (row.kind === "modify_issue") {
    return editableFields(row).filter((f) => f !== "body" && f !== "title" && changeOf(row, f) !== undefined);
  }
  if (row.kind === "create_issue") {
    const f = row.fields;
    const set: Record<string, boolean> = {
      type: !!f.type,
      milestone: !!f.milestone || !!f.milestoneRow,
      parent: !!f.parent,
      labels: f.labels.length > 0,
    };
    return editableFields(row).filter((x) => set[x]);
  }
  return [];
}

/** The fields without a value in the grid: the author can still edit them (MPV-FR-FLED). */
function otherFields(row: MapPlanRow): EditField[] {
  const shown = shownFields(row);
  return editableFields(row).filter((f) => !shown.includes(f) && !["title", "name", "body", "prompt"].includes(f));
}

/** MPV-FR-FLED: the **Edit** control of the title, or of the name of a task, beside the heading. */
export function HeadingEdit({ row }: { row: MapPlanRow }) {
  const ctx = useEdit();
  const [editing, setEditing] = useState(false);
  const [back, setBack] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    if (!editing && back) {
      setBack(false);
      button.current?.focus();
    }
  }, [editing, back]);
  const field: EditField = row.kind === "new_draft" ? "name" : "title";
  if (!ctx || !ctx.editable) return <h3 className="pp-detail__title">{rowTitle(row)}</h3>;
  const edited = ctx.edited.includes(field);
  return (
    <div className="pp-detail__titlerow">
      {editing ? (
        <Editor
          ctx={ctx}
          row={row}
          field={field}
          done={(restore) => {
            setBack(restore);
            setEditing(false);
          }}
        />
      ) : (
        <h3 className="pp-detail__title">{rowTitle(row)}</h3>
      )}
      {!editing && edited && <EditedMark field={field} />}
      {!editing && (
        <button
          ref={button}
          type="button"
          className="btn btn--ghost btn--sm"
          data-edit={field}
          aria-label={`Edit ${field} of ${rowName(row)}`}
          onClick={() => {
            ctx.store.loadBase(ctx.proposalId, ctx.agentRow);
            setEditing(true);
          }}
        >
          Edit
        </button>
      )}
      {!editing && edited && (
        <button
          type="button"
          className="btn btn--ghost btn--sm"
          aria-label={`Revert ${field} of ${rowName(row)}`}
          onClick={() => ctx.store.revertField(ctx.discussionId, ctx.proposalId, row.key, field)}
        >
          Revert
        </button>
      )}
    </div>
  );
}

/**
 * The grid of the fields of an editable row (MPV-FR-FLED): the fields that the
 * row sets or changes, each with **Edit**, its **Edited** mark, and **Revert**;
 * and one **Edit** control for each other editable field.
 */
export function EditableFields({ row }: { row: MapPlanRow }) {
  const ctx = useEdit();
  const [editing, setEditing] = useState<EditField | null>(null);
  const restore = useRef<EditField | null>(null);
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (editing !== null || restore.current === null) return;
    const field = restore.current;
    restore.current = null;
    box.current?.querySelector<HTMLElement>(`[data-edit="${field}"]`)?.focus();
  }, [editing]);
  if (!ctx) return null;
  const shown = shownFields(row);
  const others = otherFields(row);
  const catalogMissing = ctx.catalog === null;
  const needsCatalog = (f: EditField) => f === "type" || f === "milestone" || f === "parent" || f === "status" || f === "labels";
  const unavailable = (f: EditField) =>
    needsCatalog(f) && (catalogMissing || (f === "labels" && !!ctx.catalog && ctx.catalog.labels === null));
  const begin = (field: EditField) => {
    if (needsCatalog(field)) ctx.store.loadCatalog();
    ctx.store.loadBase(ctx.proposalId, ctx.agentRow);
    setEditing(field);
  };
  const editor = (field: EditField) => (
    <Editor
      ctx={ctx}
      row={row}
      field={field}
      done={(back) => {
        restore.current = back ? field : null;
        setEditing(null);
      }}
    />
  );
  const editButton = (field: EditField) => (
    <button
      type="button"
      className="btn btn--ghost btn--sm pp-edit__btn"
      data-edit={field}
      aria-label={`Edit ${FIELD_LABEL[field].toLowerCase()} of ${rowName(row)}`}
      disabled={unavailable(field)}
      title={unavailable(field) ? "The list of choices could not be read." : undefined}
      onClick={() => begin(field)}
    >
      {others.includes(field) ? `Edit ${FIELD_LABEL[field].toLowerCase()}` : "Edit"}
    </button>
  );
  // MPV-FR-CCDM: a title change of the agent shows in the grid, edited or not.
  const titleChange = row.kind === "modify_issue" ? changeOf(row, "title") : ticketChanges(row).find((c) => c.field === "title");
  return (
    <div ref={box} className="pp-editarea">
      {(shown.length > 0 || titleChange) && (
        <div className="pp-fields pp-fields--edit" data-testid="pp-fields">
          {titleChange && (
            <FieldCell label="Title">
              <ChangeValue proposal={ctx.proposal} change={titleChange} />
              {ctx.edited.includes("title") && <EditedMark field="title" />}
            </FieldCell>
          )}
          {shown.map((field) => {
            const edited = ctx.edited.includes(field);
            return (
              <FieldCell key={field} label={FIELD_LABEL[field]}>
                {editing === field ? (
                  editor(field)
                ) : (
                  <>
                    <ValueView ctx={ctx} row={row} field={field} />
                    {edited && <EditedMark field={field} />}
                    {editButton(field)}
                    {edited && (
                      <button
                        type="button"
                        className="btn btn--ghost btn--sm pp-edit__btn"
                        aria-label={`Revert ${FIELD_LABEL[field].toLowerCase()} of ${rowName(row)}`}
                        onClick={() => ctx.store.revertField(ctx.discussionId, ctx.proposalId, row.key, field)}
                      >
                        Revert
                      </button>
                    )}
                  </>
                )}
              </FieldCell>
            );
          })}
        </div>
      )}
      {others.length > 0 && (
        <div className="pp-addfields" role="group" aria-label="Other fields">
          {others.map((field) => (editing === field ? <div key={field} className="pp-addfields__ed"><span className="pp-fields__k">{FIELD_LABEL[field]}</span>{editor(field)}</div> : <span key={field}>{editButton(field)}</span>))}
        </div>
      )}
    </div>
  );
}

function FieldCell({ label, children }: { label: string; children: ReactNode }) {
  return (
    <>
      <span className="pp-fields__k">{label}</span>
      <div className="pp-fields__v">{children}</div>
    </>
  );
}

/** MPV-FR-BDED: the body as Markdown text in a text area. */
export function BodyEditor({ row, field, done }: { row: MapPlanRow; field: "body" | "prompt"; done: (restoreFocus: boolean) => void }) {
  const ctx = useEdit();
  const area = useRef<HTMLTextAreaElement>(null);
  const closed = useRef(false);
  const initial = initialBody(ctx, row);
  const [value, setValue] = useState(initial);
  const dirty = useRef(false);
  useEffect(() => {
    if (!dirty.current) setValue(initial);
  }, [initial]);
  useEffect(() => area.current?.focus(), []);
  if (!ctx) return null;
  const commit = (restore: boolean) => {
    if (closed.current) return;
    closed.current = true;
    if (value !== initial) {
      ctx.store.setEdit(ctx.discussionId, ctx.proposalId, row.key, field, field === "body" ? { body: value } : { prompt: value });
    }
    done(restore);
  };
  return (
    <textarea
      ref={area}
      className="pp-input pp-input--body"
      aria-label={`Edit ${FIELD_LABEL[field].toLowerCase()} of ${rowName(row)}`}
      rows={10}
      spellCheck={false}
      value={value}
      onChange={(e) => {
        dirty.current = true;
        setValue(e.target.value);
      }}
      onKeyDown={keyHandler(
        () => commit(true),
        () => {
          if (closed.current) return;
          closed.current = true;
          done(true);
        },
        true,
      )}
      onBlur={() => commit(false)}
    />
  );
}

/** The Markdown text that the body editor starts with. */
function initialBody(ctx: EditContextValue | null, row: MapPlanRow): string {
  if (row.kind === "new_draft") return row.fields.body;
  if (row.kind === "create_issue") return row.fields.body ?? "";
  if (row.kind !== "modify_issue") return "";
  const change = changeOf(row, "body");
  if (change) return typeof change.after === "string" ? change.after : "";
  const now = nowValue(ctx?.base ?? null, "body");
  return typeof now === "string" ? now : "";
}
