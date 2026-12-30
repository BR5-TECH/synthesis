/**
 * One part of the review page (`DPR-dashboard-proposal-review.md`
 * DPR-FR-NFQX, DPR-FR-IYHP, DPR-FR-CMZE to DPR-FR-XRAV, DPR-FR-LWFN): what it
 * is, its name, its fields, and its full text, with its acts.
 */
import { useState, type ReactNode } from "react";

import * as api from "../../../api";
import { logWarn } from "../../../logging";
import { factoryErrorCode } from "../../../state/factoryErrors";
import { showFactoryRefusal } from "../../../state/factoryToasts";
import { sameText, ticketLine, ticketOf, type TicketLine } from "../../../state/mapPlan/ticket";
import { editedFieldsOf, isEditable } from "../../../state/mapPlan/edits";
import { rowId, rowTitle } from "../../../state/mapPlan/derive";
import type { PartChange } from "../../../state/mapPlan/readTexts";
import type { FactoryItem, FactoryState, MapPlanProposal, MapPlanRow, TicketRef } from "../../../types";
import { bodiesOf, BodyDiffView, TextDiff } from "../../MapPlanProposal/BodyDiff";
import { EditableFields, HeadingEdit } from "../../MapPlanProposal/EditFields";
import { EditContext, EditedMark, useEdit } from "../../MapPlanProposal/editContext";
import { Fields } from "../../MapPlanProposal/Fields";
import { errorText } from "../../MapPlanProposal/words";
import { useMapPlan } from "../../MapPlanProposal";
import { PartText } from "./PartText";
import { partState, textOf, whatOf, whenOf, type KindOfType, type Part } from "./proposalModel";

/** What the part says beside what it is: where it goes, what it cites, and when it starts. */
function placeOf(part: Part, parts: readonly Part[]): string {
  const { row } = part;
  if (row.kind === "new_draft") {
    const feature = part.head === null ? row.fields.item?.name : undefined;
    return [whenOf(part, parts), feature ? `for ${feature}` : null].filter(Boolean).join(", ");
  }
  if (row.kind !== "create_issue") return "";
  // A new milestone of the proposal stands above its features already.
  const milestone = row.fields.milestone?.title ?? null;
  const cites = row.fields.hld ?? [];
  return [milestone ? `in ${milestone}` : null, cites.length > 0 ? `cites ${cites.join(", ")}` : null].filter(Boolean).join(", ");
}

/** DPR-FR-EMTW: the ticket that the part takes, as a link to its page on GitHub. */
function TicketLink({ ticket }: { ticket: TicketRef }) {
  return (
    <button
      type="button"
      className="dash-link"
      onClick={() => {
        api.openTrackerLink(ticket.url).catch((e: unknown) => {
          logWarn(["frontend"], "ticket not opened", { code: factoryErrorCode(e) });
          showFactoryRefusal("The ticket could not be opened", e);
        });
      }}
    >
      Ticket #{ticket.number}
    </button>
  );
}

/** DPR-FR-AWMC, DPR-FR-YFJU: what the decision changes in the ticket on GitHub, and the act that keeps it. */
function TicketNote({ line, ticket, keeps, onKeep }: { line: TicketLine; ticket: TicketRef; keeps: boolean; onKeep: ((keep: boolean) => void) | null }) {
  return (
    <p className="dash-part__note" role="status">
      {line.changes === null ? `Ticket #${ticket.number} stays as it is on GitHub.` : `This also changes ${line.changes} of ticket #${ticket.number} on GitHub.`}{" "}
      {/* One button for both acts, so the focus stays on it. */}
      {onKeep && (
        <button type="button" className="dash-link" onClick={() => onKeep(!keeps)}>
          {keeps ? "Take the change" : "Keep the ticket as it is"}
        </button>
      )}
    </p>
  );
}

/** DPR-FR-GOTB: the text as Markdown, open for editing at once. It goes to the draft when the field loses the focus. */
function TextEditor({ row, text, label }: { row: MapPlanRow; text: string; label: string }) {
  const ctx = useEdit();
  const [value, setValue] = useState(text);
  if (!ctx) return null;
  const field = row.kind === "new_draft" ? "prompt" : "body";
  return (
    <textarea
      className="pp-input pp-input--body dash-part__editor"
      aria-label={`Text of ${label}`}
      spellCheck={false}
      value={value}
      onChange={(e) => setValue(e.target.value)}
      onKeyDown={(e) => {
        if (e.key !== "Escape") return;
        // The page keeps open, and the text goes back to what it was.
        e.preventDefault();
        e.stopPropagation();
        setValue(text);
      }}
      onBlur={() => {
        if (value !== text) ctx.store.setEdit(ctx.discussionId, ctx.proposalId, row.key, field, { [field]: value });
      }}
    />
  );
}

export function ProposalPart({
  part,
  parts,
  proposal,
  agentRow,
  before,
  factory,
  kindOf,
  busy,
  canLeaveOut,
  onLeaveOut,
  onTakeBack,
  onDiscuss,
  onOpen,
  children,
}: {
  part: Part;
  parts: readonly Part[];
  /** The proposal with the edits of the author. */
  proposal: MapPlanProposal;
  agentRow: MapPlanRow;
  /** DPR-FR-CMZE: what the agent changed since the author read the part, or null. */
  before: PartChange | null;
  factory: FactoryState | null;
  kindOf: KindOfType;
  busy: boolean;
  canLeaveOut: boolean;
  onLeaveOut: () => void;
  onTakeBack: () => void;
  onDiscuss: () => void;
  /** Open a decided item in its place. */
  onOpen: (item: FactoryItem) => void;
  children?: ReactNode;
}) {
  const { store } = useMapPlan();
  const [editing, setEditing] = useState(false);
  // A text that an act sets, and not the author in the field, opens the field anew.
  const [textTurn, setTextTurn] = useState(0);
  const { row } = part;
  const waits = row.state === "waiting";
  const out = row.state === "rejected" && proposal.rows.some((r) => r.state === "waiting");
  const state = partState(part, proposal, factory);
  const editable = waits && isEditable(agentRow, busy);
  const edited = editedFieldsOf(agentRow, store.draftOf(proposal.id, row.key), store.baseOf(proposal.id, row.key));
  const changes = row.kind === "modify_issue" || row.kind === "modify_draft" || row.kind === "modify_milestone";
  const text = textOf(row);
  const id = rowId(proposal.id, row.key);
  const discarded = store.snapshot().discarded.get(id);
  const label = part.level === "task" && part.number !== null ? `Task ${part.number}` : whatOf(row, proposal, kindOf);
  const place = placeOf(part, parts);
  const bodies = changes ? bodiesOf(row) : null;
  const ticket = ticketOf(row);
  const ticketNote = ticket && waits ? ticketLine(proposal, row, agentRow) : null;
  // A Flow plan takes the words of the ticket and changes nothing in it, so there is no old value.
  const against = ticket && proposal.source !== "file" ? ticket : null;
  const oldTitle = before?.title ?? (against && against.title !== rowTitle(row) ? against.title : null);
  const oldText = before?.text && before.text !== text ? before.text : against && !sameText(against.body, text) ? against.body : null;
  const setTicketText = (keep: boolean) => {
    const at = [proposal.discussionId, proposal.id, row.key] as const;
    if (!ticket) return;
    setTextTurn((n) => n + 1);
    if (keep) {
      store.setEdit(...at, "title", { title: ticket.title });
      store.setEdit(...at, "body", { body: ticket.body });
    } else {
      store.revertField(...at, "title");
      store.revertField(...at, "body");
    }
  };
  const keeps = ticket !== null && ticket.title === rowTitle(row) && sameText(ticket.body, text);
  return (
    <section className="dash-part" data-part={row.key} data-out={out || undefined} aria-label={rowTitle(row)} tabIndex={-1} data-testid={`proposal-part-${row.key}`}>
      <div className="dash-part__head">
        <b>{label}</b>
        {ticket && <TicketLink ticket={ticket} />}
        {place && <span>{place}</span>}
        {edited.length > 0 && <EditedMark field="row" />}
        {before && <span className="badge badge--ok">{before.added ? "new" : "changed"}</span>}
        <span className="dash-part__space" />
        <span className="dash-part__acts">
        {state && !out && (
          <span className="dash-part__state">
            <span className={`dot dot--${state.dot}`} aria-hidden="true" />
            {state.words}
          </span>
        )}
        {state?.item && (
          <button type="button" className="btn btn--ghost btn--sm" onClick={() => onOpen(state.item!)} aria-label={`Open ${rowTitle(row)}`}>
            {state.item.status === "running" ? "Open the run" : "Open"}
          </button>
        )}
        {editable && (
          <button type="button" className="btn btn--ghost btn--sm" aria-pressed={editing} onClick={() => setEditing((v) => !v)} aria-label={`${editing ? "Close the edit of" : "Edit"} ${rowTitle(row)}`}>
            {editing ? "Done" : "Edit"}
          </button>
        )}
        {waits && (
          <button type="button" className="btn btn--ghost btn--sm" onClick={onDiscuss} aria-label={`Discuss ${rowTitle(row)}`}>
            Discuss
          </button>
        )}
        {waits && canLeaveOut && (
          <button type="button" className="btn btn--ghost btn--sm" disabled={busy} onClick={onLeaveOut} aria-label={`Leave out ${rowTitle(row)}`}>
            Leave out
          </button>
        )}
        {out && (
          <button type="button" className="btn btn--ghost btn--sm" disabled={busy} onClick={onTakeBack} aria-label={`Take back ${rowTitle(row)}`}>
            Take it back
          </button>
        )}
        </span>
      </div>
      {row.state === "failed" && (
        <p className="dash-card__error" role="alert">
          {errorText(row)}
        </p>
      )}
      {discarded && (
        <p className="dash-part__note" role="status">
          {discarded}
        </p>
      )}
      {ticket && ticketNote && (
        <TicketNote
          line={ticketNote}
          ticket={ticket}
          keeps={keeps}
          onKeep={editable && ticketNote.canKeep ? setTicketText : null}
        />
      )}
      {editing && editable ? (
        <EditContext.Provider
          value={{
            store,
            discussionId: proposal.discussionId,
            proposalId: proposal.id,
            proposal,
            agentRow,
            editable,
            edited,
            catalog: store.snapshot().catalog,
            base: store.baseOf(proposal.id, row.key),
            draft: store.draftOf(proposal.id, row.key),
          }}
        >
          <HeadingEdit row={row} />
          {row.kind !== "new_draft" && <EditableFields row={row} />}
          {changes || row.kind === "create_milestone" ? <BodyDiffView row={row} /> : <TextEditor key={`${textTurn} ${textOf(agentRow)}`} row={row} text={text} label={rowTitle(row)} />}
        </EditContext.Provider>
      ) : (
        <>
          <h4 className="dash-part__name">
            {oldTitle && (
              <>
                <del>{oldTitle}</del>{" "}
              </>
            )}
            {rowTitle(row)}
          </h4>
          {changes && <Fields proposal={proposal} row={row} />}
          {/* DPR-FR-AWMC: the title and the text of a ticket show in their own places. */}
          {against && waits && <Fields proposal={proposal} row={row} without={["title"]} />}
          {changes ? bodies && <TextDiff before={bodies.before ?? ""} after={bodies.after ?? ""} /> : oldText !== null ? <TextDiff before={oldText} after={text} /> : text.trim() !== "" && <PartText text={text} />}
          {children}
        </>
      )}
    </section>
  );
}
