/**
 * The backend of the harness with sample data that reads well in a public
 * picture (DOC-FR-XAQB): one story of `acme`, a team that builds a payments
 * product. `demo-words.ts` replaces words in each answer, and `ANSWERS` changes
 * the answer of one command where words are not enough.
 */
import * as core from "../../../.claude/skills/engineer/harness/mock-core";
import {
  EMAILS,
  EMAILS_QUESTIONS,
  EMAILS_TALK,
  HUNKS,
  PROPOSAL,
  REFUNDS,
  REFUNDS_TALK,
  ago,
} from "./demo-change";
import { PROJECT } from "./demo-project";
import { known, shown } from "./demo-words";

export * from "../../../.claude/skills/engineer/harness/mock-core";

type Row = Record<string, any>;
/** `answer` is the one of the harness, and `args` has the names of the harness. */
type Answer = (answer: any, args: Row) => unknown;

/** The changes of the panel: the folder, and the hours since the last edit. */
const CHANGES: Record<string, [folder: string, hours: number]> = {
  "d-18": ["Refunds", 0.3],
  "d-20": ["Refunds", 3],
  "d-4": ["Card capture", 26],
  "d-1": ["Card capture", 50],
  "d-41": ["Payouts", 74],
  "d-22": ["Payouts", 98],
  "d-2": ["Card capture", 200],
};



const ANSWERS: Record<string, Answer> = {
  ...PROJECT,
  list_drafts: (answer) => ({
    folders: ["Card capture", "Payouts", "Refunds"].map((path) => ({ path, parent: "" })),
    drafts: answer.drafts
      .filter((row: Row) => row.id in CHANGES)
      .map((row: Row) => ({
        ...row,
        folder: CHANGES[row.id][0],
        updatedAt: ago(CHANGES[row.id][1]),
        hasPendingProposal: row.id === "d-18",
        graduation: null,
        sequence: null,
        superseded: null,
      })),
  }),
  load_drafts_panel_state: (answer) => ({ ...answer, expandedFolders: ["Card capture", "Payouts", "Refunds"] }),
  load_draft_file_contents: (answer, { path }) => {
    const body = { "Mirror selection.md": REFUNDS, "Release build matrix.md": EMAILS }[path as string];
    return body ? { body, checksum: "sha-demo" } : answer;
  },
  list_draft_change_proposals: (answer, { draftId }) =>
    draftId === "d-18" ? [{ ...PROPOSAL, createdAt: ago(0.35) }] : draftId === "d-1" ? [] : answer,
  load_draft_change_proposal_hunks: (answer, { proposalId }) =>
    proposalId === "prop-3"
      ? {
          hunks: HUNKS,
          resolutions: HUNKS.map(({ anchor }) => ({
            kind: "resolved",
            start: anchor.hint_start,
            end: anchor.hint_end,
          })),
          checksum: "sha-hunks",
          legacy: false,
        }
      : answer,
  list_discussions: (answer, { target }) => {
    if (target?.draftId === "d-18") return [REFUNDS_TALK()];
    if (target?.draftId === "d-20") return new URLSearchParams(location.search).has("asks") ? [EMAILS_TALK()] : [];
    return target?.kind === "draft" || target?.kind === "artifact" ? [] : answer;
  },
  read_discussion_question_set: (answer, { discussionId }) =>
    discussionId === "disc-emails" ? EMAILS_QUESTIONS() : answer,

  // The push of the harness, which never ends, is in each status bar.
  list_in_flight_operations: () => [],
};

export async function invoke(command: string, args?: unknown, options?: unknown): Promise<unknown> {
  const asked = known(args) as Row;
  const call = core.invoke as (...all: unknown[]) => Promise<unknown>;
  const change = ANSWERS[command];
  if (!change) return shown(await call(command, asked, options));
  // An answer that needs nothing of the harness also stands when the harness refuses.
  if (change.length === 0) return shown(change(null, {}));
  return shown(change(await call(command, asked, options), asked ?? {}));
}
