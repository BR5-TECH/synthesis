/**
 * The card of the edits of one or more documents (`DCC-decision-cards.md`
 * DCC-FR-UFFJ, DCC-FR-FVVS, DCC-FR-ALGV, DCC-FR-XVCS, DCC-FR-BVEL). The edits
 * themselves stand in the document at the right; the card lists them, and a row
 * and its edit in the document are one state.
 */
import { Fragment, useCallback, useMemo, useState } from "react";

import * as api from "../../../api";
import { diagramStepCounts, stepCountWords } from "../../../diagram/diagramSteps";
import { artifactReviewKey, setFocusedHunk, useTaskReviewState } from "../../../state/taskDiscussion";
import type { EditSessionStore } from "../../../state/editSessions";
import { useProposalHunks } from "../../../state/proposalHunks";
import { usePromptProposalReference } from "../../../state/promptProposals";
import type { ProjectAgent, PromptChangeProposal, ProposalHunk } from "../../../types";
import type { DecisionContext, DecisionEntry } from "../../../types/conversation";
import type { SideThing } from "../../../state/dashboardView";
import { useFactoryLoad } from "../../Factory/useFactoryLoad";
import { waitingEdits } from "../../../state/editDestinations";
import { openLanded } from "../../../state/streamFiles";
import { DestinationLine } from "../../EditRedirect";
import { Name, OpenCard, QuietLine } from "./CardParts";
import { acceptEdits, editRefusal, rejectEdits, undoEdits, type EditDecisionInput } from "./fileEdits";
import { CANCELLED, useDecision } from "./useDecision";

export interface EditReference {
  proposalId: string;
  artifactId: string;
  path: string;
}

const fileName = (path: string) => path.split("/").pop() ?? path;
const editsWord = (n: number) => `${n} ${n === 1 ? "edit" : "edits"}`;

/** DCC-FR-ALGV: the title that the agent gave, else the first words of the new text. */
export function editTitle(hunk: Pick<ProposalHunk, "title" | "after" | "before" | "diagram">): string {
  if (hunk.title) return hunk.title;
  if (hunk.diagram) return "The drawing";
  const text = (hunk.after || hunk.before || "").replace(/^[\s#>*\-\d.]+/, "").replace(/[*_`]/g, "").trim();
  const words = text.split(/\s+/).slice(0, 9).join(" ");
  const title = words.length < text.length ? `${words}…` : words;
  return hunk.after ? title : `Remove: ${title}`;
}

/** DCC-FR-UFFJ: `1 step new, 3 changed`. Null for an edit of the text. */
export function stepWords(hunk: Pick<ProposalHunk, "before" | "after" | "diagram">): string | null {
  return hunk.diagram && hunk.before && hunk.after ? stepCountWords(diagramStepCounts(hunk.before, hunk.after)) : null;
}

const STATE_WORDS: Record<string, string> = { accepted: "Accepted", rejected: "Rejected", withdrawn: "Withdrawn", discussing: "You discuss it" };

function EditRows({
  reference,
  shows,
  onShow,
}: {
  reference: EditReference;
  /** Whether the document of the rows shows now. */
  shows: boolean;
  onShow: (thing: SideThing) => void;
}) {
  const reading = useProposalHunks(reference.proposalId, "prompt");
  const held = usePromptProposalReference(reference.artifactId, reference.proposalId);
  const review = useTaskReviewState(artifactReviewKey(reference.artifactId));
  const document = useDocumentText(reference.artifactId);
  if (!reading || reading.status === "reading") return <p className="dash-card__text">Reading the edits…</p>;
  if (reading.status === "failed") return <p className="dash-card__text">The edits could not be read.</p>;
  const states = new Map(held.kind === "known" ? held.proposal.ledger.map((row) => [row.id, row.state]) : []);
  const hunks = reading.hunks.hunks.filter((h) => states.get(h.id) !== "withdrawn");
  return (
    <ol className="dash-edits">
      {hunks.map((hunk, at) => {
        const state = states.get(hunk.id) ?? "pending";
        const steps = stepWords(hunk);
        return (
          <li key={hunk.id}>
            <button
              type="button"
              data-current={(shows && review.focusedHunkId === hunk.id) || undefined}
              data-state={state}
              onClick={() => {
                setFocusedHunk(artifactReviewKey(reference.artifactId), hunk.id);
                onShow({ kind: "document", path: reference.path, hunkId: hunk.id });
              }}
            >
              <b>{at + 1}</b>
              <span>
                {editTitle(hunk)}
                {steps && <small>{steps}</small>}
              </span>
              <em>{STATE_WORDS[state] ?? (hunk.diagram ? "Diagram" : (sectionAt(document, hunk.anchor.hint_start) ?? ""))}</em>
            </button>
          </li>
        );
      })}
    </ol>
  );
}

/**
 * DCC-FR-ALGV: the nearest heading above the byte `at` of `text`, or null. The
 * anchor of an edit counts bytes. The line of the byte counts whole, so an edit
 * in a heading has that heading.
 */
export function sectionAt(text: string, at: number): string | null {
  const above = new TextDecoder().decode(new TextEncoder().encode(text).slice(0, at)).length;
  const end = text.indexOf("\n", above);
  const headings = [...text.slice(0, end < 0 ? text.length : end).matchAll(/^#{1,6}[ \t]+(.+)$/gm)];
  const last = headings[headings.length - 1]?.[1];
  return last ? last.replace(/[*_`]|\s#+$/g, "").trim() : null;
}

/** The text of the document, for the sections. A read that fails leaves them out. */
function useDocumentText(artifactId: string): string {
  const load = useCallback(() => api.loadArtifactContentsById(artifactId).then((read) => read.body), [artifactId]);
  return useFactoryLoad("card_document", load, { enabled: true, key: artifactId }).data ?? "";
}

/** DCC-FR-PSCY: where the edits that wait go. */
function GoesLine({ proposal, busy }: { proposal: PromptChangeProposal | undefined; busy: boolean }) {
  return proposal ? (
    <div className="dash-edits__goes">
      <DestinationLine edits={waitingEdits(proposal)} disabled={busy} />
    </div>
  ) : null;
}

/** DCC-FR-PSCY: where the accepted edits are, where that is not the active worktree. */
function Landed({ proposal }: { proposal: PromptChangeProposal | undefined }) {
  const landed = proposal?.elsewhere;
  if (!landed) return null;
  const waits = landed.destination.kind === "task_start";
  return (
    <>
      {waits ? ", for the start of " : ", on "}
      <Name onOpen={openLanded(landed, proposal.path)}>{landed.name}</Name>
    </>
  );
}

/** The undecided hunks of a proposal, in proposal order. */
export const waitingOf = (proposal: PromptChangeProposal) =>
  proposal.ledger.filter((row) => row.state === "pending" || row.state === "discussing").map((row) => row.id);

export function EditsCard({
  references,
  at,
  sessions,
  agents,
  entries,
  here,
  shown,
  onShow,
  onDecided,
  onClose,
}: {
  /** DCC-FR-XVCS: the documents of one comment, in its order. */
  references: readonly EditReference[];
  at: DecisionContext;
  sessions: EditSessionStore;
  agents: readonly ProjectAgent[];
  /** The decisions on edits, for the line of a card that is decided. */
  entries: readonly DecisionEntry[];
  /** The document that the surface of the card shows: the card has no link to it. */
  here?: string | null;
  /** DCC-FR-FVVS: the document that shows now, beside the card or in its tab. */
  shown?: string | null;
  onShow: (thing: SideThing) => void;
  onDecided?: () => void;
  onClose?: () => void;
}) {
  // One hook call for each document: the count of a comment never changes.
  const readings = references.map((r) => usePromptProposalReference(r.artifactId, r.proposalId)); // eslint-disable-line react-hooks/rules-of-hooks
  const { busy, error, decide } = useDecision(() => onDecided?.());
  const [, setTurn] = useState(0);
  const proposals = readings.flatMap((r) => (r.kind === "known" ? [r.proposal] : []));
  const waiting = proposals.map((p) => ({ proposal: p, ids: waitingOf(p) }));
  const open = waiting.reduce((n, w) => n + w.ids.length, 0);
  const total = proposals.reduce((n, p) => n + p.hunkCount, 0);
  const input = (proposal: PromptChangeProposal): EditDecisionInput => ({ proposal, sessions, agents, at });
  const names = useMemo(() => references.map((r) => fileName(r.path)), [references]);
  const where = references.length === 1 ? names[0] : `${references.length} documents`;
  /** The names, each of which opens its document, but not the one that the surface of the card shows. */
  const files = references.map((r, i) => (
    <Fragment key={r.proposalId}>
      {i > 0 && ", "}
      <Name onOpen={r.path === here ? null : () => onShow({ kind: "document", path: r.path })}>{names[i]}</Name>
    </Fragment>
  ));

  if (readings.some((r) => r.kind === "unresolved")) {
    return <QuietLine>Reading the edits in {files}…</QuietLine>;
  }
  if (proposals.length === 0) {
    return <QuietLine testId="card-closed">Closed the edits in {files}. They are no longer there.</QuietLine>;
  }

  const each = async (act: (input: EditDecisionInput, ids: string[]) => Promise<unknown>) => {
    let decided = 0;
    // DCC-FR-XVCS: the last decision tells the agent, and its turn reads each one before.
    let send: (() => void) | null = null;
    const tell = (next: () => void) => {
      send = next;
    };
    try {
      for (const { proposal, ids } of waiting) {
        if (ids.length === 0) continue;
        const outcome = await act({ ...input(proposal), tell }, ids);
        // What was decided before the author cancelled stays decided.
        if (outcome === CANCELLED) return decided === 0 ? CANCELLED : undefined;
        decided += 1;
        const stopped = (outcome as { stopped?: { error?: string } } | null)?.stopped;
        if (stopped) throw new Error(stopped.error ?? "One edit could not be accepted. Look at it in the document.");
      }
    } finally {
      (send as (() => void) | null)?.();
    }
    setTurn((n) => n + 1);
  };

  if (open === 0) {
    const accepted = proposals.reduce((n, p) => n + p.ledger.filter((row) => row.state === "accepted").length, 0);
    const undoable = proposals.filter((p) => (p.undoable?.length ?? 0) > 0);
    const last = entries
      .filter((e) => e.kind === "edits" && references.some((r) => r.path === e.subject.ref) && e.outcome !== "undone")
      .pop();
    const undo =
      undoable.length > 0 ? (
        <button
          type="button"
          className="dash-link"
          disabled={busy}
          onClick={() =>
            void decide("undo_edits", async () => {
              let undone = 0;
              for (const p of undoable) {
                if ((await undoEdits(input(p))) === CANCELLED) return undone === 0 ? CANCELLED : undefined;
                undone += 1;
              }
            }, editRefusal)
          }
        >
          Undo
        </button>
      ) : null;
    return (
      <>
        <QuietLine at={last?.at ?? proposals[proposals.length - 1].decidedAt} action={undo} testId="card-edits-decided">
          {accepted > 0 ? "Accepted" : "Rejected"} {accepted > 0 && accepted < total ? `${accepted} of ` : ""}
          {editsWord(total)} in {files}
          {accepted > 0 && <Landed proposal={proposals.find((p) => p.elsewhere)} />}
        </QuietLine>
        {error && (
          <p className="dash-card__error" role="alert">
            {error}
          </p>
        )}
      </>
    );
  }

  const next = (waiting.find((w) => w.ids.length > 0) ?? waiting[0]).proposal.path;
  return (
    <OpenCard
      title={open === total ? `${editsWord(total)} in ${where}` : `${open} of ${editsWord(total)} in ${where} wait`}
      aside={next === here ? undefined : (
        <button
          type="button"
          className="dash-link"
          onClick={() => onShow({ kind: "document", path: next })}
        >
          Open the document
        </button>
      )}
      error={error}
      onClose={onClose}
      testId="card-edits"
      note="Or decide each one in the text"
      actions={
        <>
          <button
            type="button"
            className="btn btn--primary btn--sm"
            disabled={busy}
            onClick={(event) => {
              event.currentTarget.focus();
              void decide("accept_edits", () => each(acceptEdits), editRefusal);
            }}
          >
            {busy ? "Working…" : open === 1 ? "Accept" : `Accept all ${open}`}
          </button>
          <button
            type="button"
            className="btn btn--ghost btn--sm"
            disabled={busy}
            onClick={() => void decide("reject_edits", () => each(rejectEdits), editRefusal)}
          >
            {open === 1 ? "Reject" : "Reject all"}
          </button>
        </>
      }
    >
      {references.map((r) => (
        <div key={r.proposalId}>
          {references.length > 1 && <p className="dash-edits__file">{fileName(r.path)}</p>}
          <EditRows reference={r} shows={r.path === shown} onShow={onShow} />
          <GoesLine proposal={waiting.find((w) => w.proposal.id === r.proposalId && w.ids.length > 0)?.proposal} busy={busy} />
        </div>
      ))}
    </OpenCard>
  );
}
