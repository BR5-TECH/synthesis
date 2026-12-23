/*
 * The plan proposal of a change request set (MPV-FR-HSIW to MPV-FR-WKWS,
 * MPV-FR-BRYT, MPV-FR-XNOL), for UI auditing only.
 *
 * With `?changeSetProposal`, the docked discussion of the change request tab of
 * Card capture (`f1`) holds one proposal that reworks its change requests: a
 * `modify_draft` of d-1 (name, order, prompt), a `drop_draft` of d-5, two
 * `new_draft` rows (one with an order), and one failed row of each reworking
 * kind. An accept changes the unpublished change requests of `mock-factory.ts`
 * and emits `map-plan-proposals-changed`. The name of a draft record does not
 * change, because the records are in `mock-core.ts`.
 */

import { reworkUnpublished } from "./mock-factory";
import { NOT_HANDLED } from "./mock-github-polling";

const AT = "2026-12-20T09:30:00Z";
const PROPOSAL = "pp-change-set";
const FEATURE = { id: "f1", name: "Card capture", kind: "feature" };
const T3 = { item: "t3", name: "3DS challenge for cards that the issuer flags as high risk" };

const row = (key: string, kind: string, fields: any, over: any = {}) => ({
  key,
  kind,
  fields,
  state: "waiting",
  blockedBy: null,
  error: null,
  result: null,
  ...over,
});

const PROMPT_BEFORE = [
  "# Card form",
  "",
  "The form takes the card number, the expiry, and the CVC.",
  "",
  "## Acceptance criteria",
  "",
  "- A wrong number shows an error.",
  "",
].join("\n");
const PROMPT_AFTER = [
  "# Card form",
  "",
  "The form takes the card number, the expiry, and the CVC, and it keeps none of them.",
  "",
  "## Acceptance criteria",
  "",
  "- A wrong number shows an error at the field.",
  "- The form works with the keyboard alone.",
  "",
].join("\n");

let discussionId = "";
const rows: any[] = [
  row("cs-mod", "modify_draft", {
    draftId: "d-1",
    name: "Worktree cleanup command",
    item: FEATURE,
    changes: [
      {
        field: "name",
        before: "Worktree cleanup command",
        after: "Card form with inline errors, keyboard entry, and no storage of the card number at any step of the checkout",
      },
      { field: "after", before: [{ draft: "d-2", name: "Comments export" }], after: [{ row: "cs-new" }, T3] },
      { field: "body", before: PROMPT_BEFORE, after: PROMPT_AFTER },
    ],
  }),
  row("cs-drop", "drop_draft", { draftId: "d-5", name: "Search ranking rules", item: FEATURE }),
  row("cs-new", "new_draft", {
    name: "Session restore",
    body: "Restore a checkout that the shopper left, without the card number.",
    item: FEATURE,
    after: [{ draft: "d-2", name: "Comments export" }, T3],
  }),
  row("cs-new-2", "new_draft", {
    name: "Attachment thumbnails",
    body: "Show the brand of the card beside its number.",
    item: FEATURE,
  }),
  row(
    "cs-mod-failed",
    "modify_draft",
    {
      draftId: "d-2",
      name: "Comments export",
      item: FEATURE,
      changes: [{ field: "name", before: "Comments export", after: "Export of the comments" }],
    },
    {
      state: "failed",
      error: { code: "changed_on_tracker", message: "changed", retryable: false, conflict: { field: "name", current: "Comments export 2" } },
    },
  ),
  row(
    "cs-drop-failed",
    "drop_draft",
    { draftId: "d-7", name: "Stale branch pruning", item: FEATURE },
    { state: "failed", error: { code: "change_unavailable", message: "unavailable", retryable: false } },
  ),
];

/** The agent comment that carries the proposal, for the thread `id`. */
export function changeSetComment(id: string, author: unknown) {
  discussionId = id;
  return {
    id: "cs-1",
    author,
    body: "The set has one change request too many. I propose to widen the card form, to drop the ranking rules, and to add two.",
    quotes: [],
    attachments: [{ kind: "mapPlanProposal", proposalId: PROPOSAL }],
    createdAt: AT,
  };
}

const proposal = () =>
  structuredClone({
    id: PROPOSAL,
    discussionId,
    owner: { target: { kind: "factory", surface: "change_request", subject: "f1" } },
    source: "file",
    commentId: "cs-1",
    createdAt: AT,
    rows,
  });

function accept(r: any) {
  const ids = (refs: any[]) =>
    (refs ?? []).map((o) => o.draft ?? o.item ?? rows.find((x) => x.key === o.row)?.result?.draftId).filter(Boolean);
  if (r.kind === "drop_draft") {
    r.result = {};
    reworkUnpublished("f1", r.fields.draftId, null);
  } else {
    const draftId = r.fields.draftId ?? (r.key === "cs-new" ? "d-11" : "d-12");
    const order = r.kind === "modify_draft" ? r.fields.changes.find((c: any) => c.field === "after")?.after : r.fields.after;
    r.result = { draftId };
    reworkUnpublished("f1", draftId, ids(order));
  }
  r.state = "accepted";
}

/** The proposal commands of the change request set, or NOT_HANDLED. */
export function changeSetInvoke(cmd: string, a: Record<string, any>): unknown {
  if (!discussionId || a.discussionId !== discussionId) return NOT_HANDLED;
  if (cmd === "list_map_plan_proposals") return [proposal()];
  if (!["accept_map_plan_row", "reject_map_plan_row", "reopen_map_plan_row"].includes(cmd)) return NOT_HANDLED;
  const r = rows.find((x) => x.key === a.rowKey);
  if (!r) return Promise.reject({ code: "row_not_found", message: "The row is gone." });
  if (cmd === "reopen_map_plan_row") r.state = "waiting";
  else if (r.state !== "waiting") return Promise.reject({ code: "row_decided", message: "The row is decided." });
  else if (cmd === "reject_map_plan_row") r.state = "rejected";
  else accept(r);
  queueMicrotask(() => (window as any).__fireBusEvent?.("map-plan-proposals-changed", { discussionId }));
  return proposal();
}
