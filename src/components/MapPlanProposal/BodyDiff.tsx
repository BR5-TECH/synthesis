/**
 * MPV-FR-ZFDO .. MPV-FR-RQWN: the body of a row typeset as the issue reads,
 * with a gutter mark on each added or removed block, the changed words of an
 * edited block marked inline, the changed lines of an edited code block marked
 * in a gutter of their own, and folds of unchanged blocks.
 */
import { useEffect, useMemo, useRef, useState } from "react";

import { bodyCountLabel, diffBody, type BodyBlock, type CodeLine, type Piece } from "../../diff/bodyDiff";
import { sameText, ticketOf } from "../../state/mapPlan/ticket";
import type { MapPlanRow } from "../../types";
import { Icon } from "../icons";
import { BodyEditor } from "./EditFields";
import { EditedMark, useEdit } from "./editContext";

function PieceView({ piece }: { piece: Piece }) {
  const text =
    piece.style === "strong" ? (
      <strong>{piece.text}</strong>
    ) : piece.style === "em" ? (
      <em>{piece.text}</em>
    ) : piece.style === "code" ? (
      <code>{piece.text}</code>
    ) : (
      piece.text
    );
  if (piece.mark === "ins") return <ins>{text}</ins>;
  if (piece.mark === "del") return <del>{text}</del>;
  return <>{text}</>;
}

const GUTTER: Readonly<Record<BodyBlock["mode"], string>> = { add: "+", del: "−", edit: "", ctx: "" };
const SPOKEN: Readonly<Record<BodyBlock["mode"], string>> = {
  add: "added",
  del: "removed",
  edit: "edited",
  ctx: "",
};

const LINE_GUTTER: Readonly<Record<NonNullable<CodeLine["mark"]>, string>> = { ins: "+", del: "−" };
const LINE_SPOKEN: Readonly<Record<NonNullable<CodeLine["mark"]>, string>> = { ins: "added line", del: "removed line" };

/**
 * MPV-FR-ZCWQ / MPV-FR-JVZN: a fenced code block as the issue shows it: every
 * line break and indentation kept, its language at the trailing edge, and in an
 * edited block a mark on each changed line.
 */
function CodeView({ block }: { block: BodyBlock }) {
  const lines = block.lines ?? [];
  const marked = lines.some((line) => line.mark !== undefined);
  return (
    <div className="pp-code" data-testid="pp-code" data-language={block.language ?? ""}>
      {block.language && <span className="pp-code__lang">{block.language}</span>}
      <pre className="pp-code__pre">
        <code>
          {lines.map((line, i) => (
            <span key={i} className="pp-code__line" data-mark={line.mark ?? "ctx"}>
              {marked && (
                <span className="pp-code__g" aria-hidden="true">
                  {line.mark ? LINE_GUTTER[line.mark] : " "}
                </span>
              )}
              {line.mark && <span className="pp-sr-only">{LINE_SPOKEN[line.mark]}: </span>}
              {line.text}
              {"\n"}
            </span>
          ))}
        </code>
      </pre>
    </div>
  );
}

function BlockView({ block }: { block: BodyBlock }) {
  const m = block.mode === "edit" ? "ctx" : block.mode;
  return (
    <div className="pp-b" data-m={m} data-mode={block.mode}>
      <span className="pp-b__g" aria-hidden="true">
        {GUTTER[block.mode]}
      </span>
      <div
        className={`pp-b__c pp-${block.kind === "code" ? "codeblock" : block.kind}`}
        style={block.kind === "li" && block.depth > 0 ? { marginLeft: block.depth * 16 } : undefined}
      >
        {SPOKEN[block.mode] && <span className="pp-sr-only">{SPOKEN[block.mode]}: </span>}
        {block.kind === "code" ? (
          <CodeView block={block} />
        ) : (
          block.pieces.map((piece, i) => <PieceView key={i} piece={piece} />)
        )}
      </div>
    </div>
  );
}

function Fold({ blocks, label }: { blocks: BodyBlock[]; label?: string }) {
  const [open, setOpen] = useState(false);
  if (open) {
    return (
      <>
        {blocks.map((block, i) => (
          <BlockView key={i} block={block} />
        ))}
      </>
    );
  }
  return (
    <button type="button" className="pp-fold" onClick={() => setOpen(true)} data-testid="pp-fold">
      <Icon.Unfold size={12} aria-hidden="true" />
      {label ?? `${blocks.length} unchanged blocks`}
    </button>
  );
}

/** The old and the new body of a row, or null when the row shows no body. */
export function bodiesOf(row: MapPlanRow): { before: string | null; after: string | null } | null {
  if (row.kind === "modify_issue" || row.kind === "modify_draft") {
    const change = row.fields.changes.find((c) => c.field === "body");
    if (!change) return null;
    const text = (v: unknown) => (typeof v === "string" ? v : null);
    return { before: text(change.before), after: text(change.after) };
  }
  if (row.kind === "create_issue") {
    // MPV-FR-XUMS: the text of a ticket is there already.
    const ticket = ticketOf(row);
    if (ticket) {
      const after = row.fields.body ?? "";
      return ticket.body.trim() === "" && after.trim() === "" ? null : { before: ticket.body, after: sameText(ticket.body, after) ? ticket.body : after };
    }
    return row.fields.body && row.fields.body.trim() !== "" ? { before: null, after: row.fields.body } : null;
  }
  // MPV-FR-MSKC: a milestone row shows its description in the grid of fields.
  if (row.kind === "create_milestone" || row.kind === "modify_milestone") return null;
  if (row.kind === "drop_draft") return null;
  return row.fields.body.trim() !== "" ? { before: null, after: row.fields.body } : null;
}

/** DPR-FR-CMZE: two texts as one, with the marks of what changed and no label. */
export function TextDiff({ before, after }: { before: string; after: string }) {
  const diff = useMemo(() => diffBody(before, after), [before, after]);
  return (
    <div className="pp-doc">
      {diff.items.map((item, i) =>
        item.type === "fold" ? (
          item.blocks.map((block, at) => <BlockView key={`${i}:${at}`} block={block} />)
        ) : (
          <BlockView key={i} block={item.block} />
        ),
      )}
    </div>
  );
}

export function BodyDiffView({ row }: { row: MapPlanRow }) {
  const ctx = useEdit();
  const [editing, setEditing] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const [back, setBack] = useState(false);
  useEffect(() => {
    if (!editing && back) {
      setBack(false);
      button.current?.focus();
    }
  }, [editing, back]);
  const bodies = bodiesOf(row);
  const diff = useMemo(() => (bodies ? diffBody(bodies.before, bodies.after) : null), [bodies?.before, bodies?.after]);
  // MPV-FR-BDED: an editable row always offers its body, also where the agent changed none.
  const editable = ctx !== null && ctx.editable && (row.kind === "create_issue" || row.kind === "modify_issue" || row.kind === "new_draft");
  if ((!bodies || !diff) && !editable) return null;
  const field = row.kind === "new_draft" || row.kind === "modify_draft" ? "prompt" : "body";
  const edited = ctx?.edited.includes(field) ?? false;
  const name = row.kind === "modify_issue" ? `#${row.fields.number}` : row.kind === "new_draft" ? "new task" : ticketOf(row) ? `#${ticketOf(row)!.number}` : "new issue";
  const count = !bodies || !diff ? "no change" : bodies.before === null ? "new description" : bodyCountLabel(diff);
  return (
    <section className="pp-doc" aria-label={field === "prompt" ? "Prompt" : "Body"} data-testid="pp-doc">
      <div className="pp-doc__label">
        <span>{field === "prompt" ? "Prompt" : "Body"}</span>
        {edited && <EditedMark field={field} />}
        {count && <span className="pp-doc__count">{count}</span>}
        {editable && !editing && (
          <>
            <button
              ref={button}
              type="button"
              className="btn btn--ghost btn--sm pp-edit__btn"
              aria-label={`Edit ${field} of ${name}`}
              onClick={() => {
                ctx.store.loadBase(ctx.proposalId, ctx.agentRow);
                setEditing(true);
              }}
            >
              Edit
            </button>
            {edited && (
              <button
                type="button"
                className="btn btn--ghost btn--sm pp-edit__btn"
                aria-label={`Revert ${field} of ${name}`}
                onClick={() => ctx.store.revertField(ctx.discussionId, ctx.proposalId, row.key, field)}
              >
                Revert
              </button>
            )}
          </>
        )}
      </div>
      {editing && (
        <BodyEditor
          row={row}
          field={field}
          done={(back) => {
            setEditing(false);
            setBack(back);
          }}
        />
      )}
      {!editing && diff?.items.map((item, i) =>
        item.type === "fold" ? (
          // MPV-FR-XUMS: a text with no change is there to be read.
          diff.items.length === 1 ? item.blocks.map((block, at) => <BlockView key={`${i}:${at}`} block={block} />) : <Fold key={i} blocks={item.blocks} />
        ) : <BlockView key={i} block={item.block} />,
      )}
    </section>
  );
}
