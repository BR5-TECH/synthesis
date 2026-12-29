/**
 * MPV-FR-CZDO: the one shared state of the plan proposals of the Map tab. The
 * summary rows in the discussion, the review sheet over the Delivery canvas,
 * and the marks and the ghost cards of the board all read it.
 *
 * It holds the proposals of each discussion that a view asked for, read with
 * `"list map plan proposals (discussion id)"` and kept current by `"map plan
 * proposals changed"`; the rows whose decision runs; the refusal text of each
 * row; and the open review. It decides nothing on its own: each decision is
 * one backend call (MPV-FR-XYDR).
 */
import * as api from "../../api";
import { onMapPlanProposalsChanged } from "../../events";
import { logInfo, logWarn } from "../../logging";
import { showToast } from "../toasts";
import type { GithubPlanIssueDetail, MapPlanProposal, MapPlanRow, PlanCatalog, RowEdits } from "../../types";
import type { DecisionContext } from "../../types/conversation";
import {
  acceptEdits,
  editableFields,
  editedFieldsOf,
  effectiveProposal,
  isEditable,
  keysOfField,
  normalizeDraft,
  type EditField,
} from "./edits";
import {
  firstSelection,
  isRetryable,
  nextPendingKey,
  notApprovedText,
  rowId,
  rowItemId,
  rowStatuses,
  rowTitle,
  type RowStatus,
} from "./derive";
import { onResync } from "../resync";

export type Decision = "accept" | "reject" | "reopen" | "retry";

export interface OpenReview {
  discussionId: string;
  proposalId: string;
  selectedKey: string | null;
  /** MPV-FR-KHDP: the sheet opened on its own, so it took no focus. */
  auto?: boolean;
}

/** MPV-FR-UWQL: a proposal comment that arrived in the shown thread, waiting for its proposal to be read. */
interface Arrival {
  discussionId: string;
  proposalId: string;
  onOpen?: () => void;
  /** MPV-FR-KHDK: the discussion shows the proposal as a card, so no sheet opens. */
  asCard?: (proposal: MapPlanProposal) => boolean;
}

export interface ReviewSnapshot {
  /** The proposals of a discussion: undefined before a view asks, null until the first read lands. */
  proposals: ReadonlyMap<string, MapPlanProposal[] | null>;
  /** The discussions whose last read failed while no proposal was held. */
  unavailable: ReadonlySet<string>;
  /** `rowId(proposal id, row key)` of each row whose call runs. */
  busy: ReadonlySet<string>;
  /** The refusal text of a row, by `rowId`. */
  refusals: ReadonlyMap<string, string>;
  review: OpenReview | null;
  /** MPV-FR-XAOG: the last change of a status, for assistive technology. */
  announcement: string;
  /** MPV-FR-AAFF: the handle of the agent that recorded each proposal. */
  proposers: ReadonlyMap<string, string>;
  /** DBR-FR-AGIN: the active Map thread, whose proposals mark the board. */
  activeDiscussionId: string | null;
  /** MPV-FR-LCDR: the draft edit of each row, by `rowId`. It lives in the tab alone. */
  drafts: ReadonlyMap<string, RowEdits>;
  /** MPV-FR-UPDS: the notice of each row whose draft edit an update of the agent discarded. */
  discarded: ReadonlyMap<string, string>;
  /** MPV-FR-EDDV: the issue as it is now, for each changed issue that was read, by `rowId`. */
  bases: ReadonlyMap<string, GithubPlanIssueDetail | null>;
  /** MPV-FR-PCKR: the lists of the pickers: undefined before the read, null where it failed. */
  catalog: PlanCatalog | null | undefined;
}

/** The text of a typed error of a refused call. */
export function refusalText(e: unknown): string {
  if (typeof e === "string") return e;
  if (e && typeof e === "object") {
    const { message, code } = e as { message?: unknown; code?: unknown };
    if (typeof message === "string" && message !== "") return message;
    if (typeof code === "string" && code !== "") return code;
  }
  return e instanceof Error ? e.message : "The call was refused.";
}

/** The typed code of a refused call, for the log. Never the message. */
export function refusalCode(e: unknown): string {
  if (e && typeof e === "object") {
    const { code } = e as { code?: unknown };
    if (typeof code === "string") return code;
  }
  return e instanceof Error ? e.name : typeof e;
}

/** MPV-FR-WKVL: what an applied row did, in one sentence. */
function appliedSentence(row: MapPlanRow): string {
  if (row.kind === "new_draft") return "A task was created.";
  if (row.kind === "modify_draft") return "The task was updated.";
  if (row.kind === "drop_draft") return "The task was archived.";
  if (row.kind === "create_issue" && row.result?.issueNumber !== undefined) {
    return `Issue #${row.result.issueNumber} was created.`;
  }
  if (row.kind === "modify_issue" && Array.isArray(row.result?.appliedChanges) && row.result.appliedChanges.length === 0) {
    return `Issue #${row.fields.number} needed no change, so nothing was sent.`;
  }
  if (row.kind === "modify_issue") return `Issue #${row.fields.number} was changed on GitHub.`;
  if (row.kind === "create_milestone" && row.result?.milestoneNumber !== undefined) {
    return `Milestone ${row.result.milestoneNumber} was created.`;
  }
  if (row.kind === "modify_milestone") return `Milestone ${row.fields.number} was changed on GitHub.`;
  return "The row was applied.";
}

export class MapPlanReviewStore {
  private state: ReviewSnapshot = {
    proposals: new Map(),
    unavailable: new Set(),
    busy: new Set(),
    refusals: new Map(),
    review: null,
    announcement: "",
    proposers: new Map(),
    activeDiscussionId: null,
    drafts: new Map(),
    discarded: new Map(),
    bases: new Map(),
    catalog: undefined,
  };
  private version = 0;
  private listeners = new Set<() => void>();
  /** Counts the reads of each discussion, so an older answer never replaces a newer one. */
  private sequence = new Map<string, number>();
  private unlisten: (() => void) | null = null;
  /** Counts the subscriptions to the event; a new one starts when it was released. */
  private listenGeneration = 0;
  private listening = false;
  private holders = 0;
  /** MPV-FR-PBAD: the summary-row buttons of each proposal; the newest takes the focus back. */
  private returns = new Map<string, HTMLElement[]>();
  /** MPV-FR-UWQL: the latest proposal comment that arrived and was not opened yet. */
  private arrival: Arrival | null = null;

  subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  getVersion = (): number => this.version;

  snapshot = (): ReviewSnapshot => this.state;

  private set(patch: Partial<ReviewSnapshot>) {
    this.state = { ...this.state, ...patch };
    this.version++;
    for (const listener of [...this.listeners]) listener();
  }

  /**
   * Hold the store for a view that owns it. The last release stops following
   * the event; a later `want` follows it again.
   */
  retain = (): (() => void) => {
    this.holders++;
    this.listen();
    let released = false;
    return () => {
      if (released) return;
      released = true;
      this.holders--;
      if (this.holders === 0) this.stopListening();
    };
  };

  /** Stop following the event. Tests and the last release only. */
  dispose = (): void => {
    this.stopListening();
  };

  private stopListening() {
    this.listenGeneration++;
    this.listening = false;
    this.unlisten?.();
    this.unlisten = null;
  }

  /** MPV-FR-IBSF: make sure the proposals of a discussion are held. */
  want = (discussionId: string): void => {
    this.listen();
    if (this.state.proposals.has(discussionId)) return;
    const proposals = new Map(this.state.proposals);
    proposals.set(discussionId, null);
    this.set({ proposals });
    void this.read(discussionId);
  };

  /** MPV-FR-CZDO: follow `"map plan proposals changed"` once for every discussion. */
  private listen() {
    if (this.listening) return;
    this.listening = true;
    onResync(() => {
      for (const discussionId of this.state.proposals.keys()) void this.read(discussionId);
    });
    const generation = this.listenGeneration;
    onMapPlanProposalsChanged((payload) => {
      if (this.state.proposals.has(payload.discussionId)) void this.read(payload.discussionId);
    }).then(
      (fn) => {
        if (generation !== this.listenGeneration) fn();
        else this.unlisten = fn;
      },
      () => {
        logWarn(["frontend"], "map plan proposals event could not be followed", {});
      },
    );
  }

  /** Read the proposals of a discussion again. It resolves when the answer is held, or was refused. */
  read = (discussionId: string): Promise<void> => {
    const mine = (this.sequence.get(discussionId) ?? 0) + 1;
    this.sequence.set(discussionId, mine);
    return api.listMapPlanProposals(discussionId).then(
      (list) => {
        if (this.sequence.get(discussionId) !== mine) return;
        this.hold(discussionId, Array.isArray(list) ? list : []);
      },
      () => {
        if (this.sequence.get(discussionId) !== mine) return;
        logWarn(["frontend"], "map plan proposals could not be read", {});
        if (this.state.proposals.get(discussionId) != null) return;
        const unavailable = new Set(this.state.unavailable);
        unavailable.add(discussionId);
        this.set({ unavailable });
      },
    );
  };

  /** Put a list of proposals in place, and announce each status that changed. */
  private hold(discussionId: string, list: MapPlanProposal[]) {
    const before = this.state.proposals.get(discussionId) ?? null;
    const proposals = new Map(this.state.proposals);
    proposals.set(discussionId, list);
    const unavailable = new Set(this.state.unavailable);
    unavailable.delete(discussionId);
    const changed = before === null ? [] : this.changedStatuses(before, list);
    const review = this.reselected(discussionId, before, list);
    const discards = this.reconcileDrafts(before, list);
    this.set({
      proposals,
      unavailable,
      ...(changed.length + discards.length > 0 ? { announcement: [...changed, ...discards].join(". ") } : {}),
      ...(review !== this.state.review ? { review } : {}),
    });
    this.tryArrival(discussionId);
  }

  /**
   * MPV-FR-UPDS / MPV-FR-EDAC: after a read, a draft edit of a row that left the
   * `waiting` state is dropped, and one of a row that the agent changed or
   * withdrew is discarded with a notice. A draft edit of another row stays.
   * Returns the announcements.
   */
  private reconcileDrafts(before: MapPlanProposal[] | null, list: MapPlanProposal[]): string[] {
    if (this.state.drafts.size === 0) return [];
    const drafts = new Map(this.state.drafts);
    const discarded = new Map(this.state.discarded);
    const said: string[] = [];
    for (const proposal of list) {
      for (const row of proposal.rows) {
        const id = rowId(proposal.id, row.key);
        if (!drafts.has(id)) continue;
        const was = before?.find((p) => p.id === proposal.id)?.rows.find((r) => r.key === row.key);
        if (row.state !== "waiting") {
          drafts.delete(id);
        } else if (was && JSON.stringify(was.fields) !== JSON.stringify(row.fields)) {
          drafts.delete(id);
          const text = "The agent changed this row, so your edit was discarded.";
          discarded.set(id, text);
          said.push(`${rowTitle(row)}: ${text}`);
          logInfo(["frontend"], "map plan row edit discarded", { rowKind: row.kind });
        }
      }
    }
    // A row that left the proposal takes its draft with it.
    for (const id of [...drafts.keys()]) {
      const [proposalId, key] = id.split("\u0000");
      const proposal = list.find((p) => p.id === proposalId);
      if (proposal && !proposal.rows.some((r) => r.key === key)) {
        drafts.delete(id);
        // MPV-FR-EDAC: the agent withdrew the row, so the discard is announced too.
        const gone = before?.find((p) => p.id === proposalId)?.rows.find((r) => r.key === key);
        if (gone) {
          said.push(`${rowTitle(gone)}: the agent withdrew this row, so your edit was discarded.`);
          logInfo(["frontend"], "map plan row edit discarded", { rowKind: gone.kind });
        }
      }
    }
    if (drafts.size !== this.state.drafts.size || discarded.size !== this.state.discarded.size) {
      this.state = { ...this.state, drafts, discarded };
    }
    return said;
  }

  /**
   * MPV-FR-GRTP: an update redraws the open sheet in place. The selection stays
   * on its row while the row is in the list, else it moves as MPV-FR-CAQL says.
   */
  private reselected(
    discussionId: string,
    before: MapPlanProposal[] | null,
    list: MapPlanProposal[],
  ): OpenReview | null {
    const review = this.state.review;
    if (review === null || review.discussionId !== discussionId) return review;
    const proposal = list.find((p) => p.id === review.proposalId);
    if (!proposal || proposal.rows.some((r) => r.key === review.selectedKey)) return review;
    // The next `pending` row after the place of the row that left, else the
    // first `pending` row, as after a decision.
    const held = before?.find((p) => p.id === review.proposalId)?.rows ?? [];
    const from = held.findIndex((r) => r.key === review.selectedKey);
    const later = new Set(from >= 0 ? held.slice(from + 1).map((r) => r.key) : []);
    const statuses = rowStatuses(proposal, this.state.busy);
    const next = proposal.rows.find((r, i) => later.has(r.key) && statuses[i] === "pending");
    return { ...review, selectedKey: next?.key ?? firstSelection(proposal, statuses) };
  }

  /**
   * MPV-FR-UWQL: a comment with a plan proposal arrived in the thread that the
   * Discussion column shows. Once the proposal is read, and while it has a
   * `pending` row, the sheet opens it on its own. `onOpen` runs just before,
   * so the Map tab can show the Delivery lens.
   */
  arrived = (
    discussionId: string,
    proposalId: string,
    onOpen?: () => void,
    asCard?: (proposal: MapPlanProposal) => boolean,
  ): void => {
    this.arrival = { discussionId, proposalId, ...(onOpen ? { onOpen } : {}), ...(asCard ? { asCard } : {}) };
    this.want(discussionId);
    if (this.proposalOf(discussionId, proposalId) === null) {
      // The event of the change can come before the comment or after it; a read
      // now does not wait for it.
      if (this.state.proposals.get(discussionId) != null) void this.read(discussionId);
      return;
    }
    this.tryArrival(discussionId);
  };

  private tryArrival(discussionId: string) {
    const arrival = this.arrival;
    if (arrival === null || arrival.discussionId !== discussionId) return;
    const proposal = this.proposalOf(discussionId, arrival.proposalId);
    if (proposal === null) return;
    this.arrival = null;
    if (!proposal.rows.some((r) => r.state === "waiting")) return;
    // MPV-FR-GRTP: a sheet that shows the proposal already redraws in place.
    if (this.state.review?.proposalId === proposal.id) return;
    if (arrival.asCard?.(proposal)) {
      logInfo(["frontend"], "map plan proposal shown as a card", { rows: proposal.rows.length });
      return;
    }
    arrival.onOpen?.();
    logInfo(["frontend"], "map plan review opened on its own", { rows: proposal.rows.length });
    this.openReview(discussionId, proposal.id, true);
  }

  /**
   * MPV-FR-BBQY / MPV-FR-VXHC: after decisions made in the sheet on `keys`,
   * close the sheet when no row is `pending`. Where one of those rows failed,
   * the sheet stays open and selects the first failed row.
   */
  closeWhenDecided = (discussionId: string, proposalId: string, keys: readonly string[]): void => {
    const review = this.state.review;
    if (review === null || review.proposalId !== proposalId) return;
    const proposal = this.proposalOf(discussionId, proposalId);
    if (!proposal || proposal.rows.some((r) => r.state === "waiting")) return;
    const failed = proposal.rows.find((r) => keys.includes(r.key) && r.state === "failed");
    if (failed) {
      this.select(failed.key);
      return;
    }
    logInfo(["frontend"], "map plan review closed on its own", { rows: proposal.rows.length });
    this.closeReview(true);
  };

  /** MPV-FR-XAOG: the rows whose state differs between two reads. */
  private changedStatuses(before: MapPlanProposal[], after: MapPlanProposal[]): string[] {
    const held = new Map<string, string>();
    for (const p of before) for (const r of p.rows) held.set(rowId(p.id, r.key), r.state);
    const out: string[] = [];
    for (const p of after) {
      const statuses = rowStatuses(p, new Set());
      p.rows.forEach((r, i) => {
        const was = held.get(rowId(p.id, r.key));
        if (was !== undefined && was !== r.state) out.push(`${rowTitle(r)}: ${statuses[i]}`);
      });
    }
    return out;
  }

  /** The proposal a decision answered, in place of the held one. */
  private replace(proposal: MapPlanProposal) {
    const list = this.state.proposals.get(proposal.discussionId) ?? [];
    const next = list.some((p) => p.id === proposal.id)
      ? list.map((p) => (p.id === proposal.id ? proposal : p))
      : [...list, proposal];
    this.sequence.set(proposal.discussionId, (this.sequence.get(proposal.discussionId) ?? 0) + 1);
    this.hold(proposal.discussionId, next);
  }

  /** The held proposal of a discussion, or null. */
  proposalOf = (discussionId: string, proposalId: string): MapPlanProposal | null =>
    this.state.proposals.get(discussionId)?.find((p) => p.id === proposalId) ?? null;

  private setBusy(id: string, on: boolean) {
    const busy = new Set(this.state.busy);
    if (on) busy.add(id);
    else busy.delete(id);
    this.set({ busy });
  }

  private setRefusal(id: string, text: string | null) {
    const refusals = new Map(this.state.refusals);
    if (text === null) refusals.delete(id);
    else refusals.set(id, text);
    this.set({ refusals });
  }

  /**
   * MPV-FR-XYDR: one decision on one row. Resolves true when the backend
   * answered, false when it refused or nothing was sent. A decision on a row
   * whose call runs does nothing (MPV-FR-QOPR).
   */
  decide = async (
    discussionId: string,
    proposalId: string,
    rowKey: string,
    action: Decision,
    /** MPV-FR-ROZD: the caller states the outcome in place, so no toast covers it. */
    quiet = false,
  ): Promise<boolean> => {
    const id = rowId(proposalId, rowKey);
    const row = this.proposalOf(discussionId, proposalId)?.rows.find((r) => r.key === rowKey);
    if (!row || this.state.busy.has(id)) return false;
    this.setBusy(id, true);
    this.setRefusal(id, null);
    // MPV-FR-EDAC: an accept carries the edits of the row. Reject and Undo carry none.
    const edits =
      action === "accept" ? acceptEdits(row, this.state.drafts.get(id), this.state.bases.get(id) ?? null) : null;
    logInfo(["frontend"], "map plan row decision started", {
      action,
      rowKind: row.kind,
      ...(edits ? { editedFields: editedFieldsOf(row, edits, null).join(",") } : {}),
    });
    try {
      const answered =
        action === "accept"
          ? await api.acceptMapPlanRow(discussionId, proposalId, rowKey, edits)
          : action === "reject"
            ? await api.rejectMapPlanRow(discussionId, proposalId, rowKey)
            : action === "retry"
              ? await api.retryMapPlanRow(discussionId, proposalId, rowKey)
              : await api.reopenMapPlanRow(discussionId, proposalId, rowKey);
      this.dropDraft(id);
      this.replace(answered);
      const decided = answered.rows.find((r) => r.key === rowKey);
      logInfo(["frontend"], "map plan row decided", {
        action,
        rowKind: row.kind,
        state: decided?.state ?? "unknown",
        code: decided?.error?.code ?? "",
      });
      const key = `map-plan-row-${proposalId}-${rowKey}`;
      // MPV-FR-WKVL: a retry reports as an accept does.
      const applies = action === "accept" || action === "retry";
      if (quiet) {
        // The outcome shows at the control.
      } else if (applies && decided?.state === "accepted") {
        showToast({ key, level: "Info", title: "Plan change applied", body: [appliedSentence(decided), notApprovedText(decided)].filter(Boolean).join(" "), address: null });
      } else if (applies && decided?.state === "failed") {
        showToast({ key, level: "Error", title: "Plan change failed", body: decided.error?.message ?? "", address: null });
      }
      return true;
    } catch (e) {
      logWarn(["frontend"], "map plan row decision refused", { action, rowKind: row.kind, code: refusalCode(e) });
      const text = refusalText(e);
      this.setRefusal(id, text);
      if (!quiet) showToast({
        key: `map-plan-row-${proposalId}-${rowKey}`,
        level: "Error",
        title:
          action === "accept"
            ? "Plan change not accepted"
            : action === "reject"
              ? "Plan change not rejected"
              : action === "retry"
                ? "Plan change not retried"
                : "Plan change not reopened",
        body: text,
        address: null,
      });
      // The held rows may be older than the backend's, so read them again.
      void this.read(discussionId);
      return false;
    } finally {
      this.setBusy(id, false);
    }
  };

  /**
   * DPR-FR-RVEH: reject each row that waits, as one act with one reason. It throws the
   * refusal of the core.
   */
  rejectWaiting = async (discussionId: string, proposalId: string, at?: DecisionContext): Promise<void> => {
    const rows = this.proposalOf(discussionId, proposalId)?.rows.filter((r) => r.state === "waiting") ?? [];
    if (rows.length === 0) return;
    const ids = rows.map((r) => rowId(proposalId, r.key));
    ids.forEach((id) => this.setBusy(id, true));
    try {
      const answered = await api.rejectMapPlanRows(discussionId, proposalId, rows.map((r) => r.key), at);
      ids.forEach((id) => this.dropDraft(id));
      this.replace(answered);
      logInfo(["frontend"], "map plan rows rejected", { rows: rows.length });
    } catch (e) {
      logWarn(["frontend"], "map plan rows not rejected", { rows: rows.length, code: refusalCode(e) });
      void this.read(discussionId);
      throw e;
    } finally {
      ids.forEach((id) => this.setBusy(id, false));
    }
  };

  /**
   * MPV-FR-TWSY: decide each `pending` row that is not blocked, one after the
   * other, in proposal order. A pass that unblocks a row listed before its
   * parent is followed by another pass; each row is sent at most once.
   */
  decideAll = async (
    discussionId: string,
    proposalId: string,
    action: "accept" | "reject",
    quiet = false,
    /** DPR-FR-TLXD: the rows that the decision covers, as each one is now. */
    covers: (row: MapPlanRow) => boolean = () => true,
  ): Promise<string[]> => {
    const sent = new Set<string>();
    for (let progress = true; progress; ) {
      progress = false;
      const keys = this.proposalOf(discussionId, proposalId)?.rows.map((r) => r.key) ?? [];
      for (const key of keys) {
        const row = this.proposalOf(discussionId, proposalId)?.rows.find((r) => r.key === key);
        if (!row || row.state !== "waiting" || sent.has(key) || !covers(row)) continue;
        // MPV-FR-EDDV: the block that the edited parent or milestone gives decides.
        const held = this.proposalOf(discussionId, proposalId);
        const view = held ? this.viewOf(held).rows.find((r) => r.key === key) : undefined;
        if (action === "accept" && (view ?? row).blockedBy !== null) continue;
        sent.add(key);
        if (await this.decide(discussionId, proposalId, key, action, quiet)) progress = true;
      }
    }
    return [...sent];
  };

  /** MPV-FR-LCDR: the draft edit of a row, or undefined. */
  draftOf = (proposalId: string, rowKey: string): RowEdits | undefined =>
    this.state.drafts.get(rowId(proposalId, rowKey));

  /** MPV-FR-EDDV: the issue of a changed row as it is now, or null where it was not read. */
  baseOf = (proposalId: string, rowKey: string): GithubPlanIssueDetail | null =>
    this.state.bases.get(rowId(proposalId, rowKey)) ?? null;

  /**
   * MPV-FR-EDDV: the proposal as it would be after the draft edits of its rows.
   * The operation, the field changes, the blocked state, and the summary read it.
   */
  viewOf = (proposal: MapPlanProposal): MapPlanProposal =>
    effectiveProposal(
      proposal,
      (key) => this.draftOf(proposal.id, key),
      (key) => this.baseOf(proposal.id, key),
    );

  /** MPV-FR-EDMK: the fields of a row that its draft really edits. */
  editedFields = (proposal: MapPlanProposal, rowKey: string): EditField[] => {
    const row = proposal.rows.find((r) => r.key === rowKey);
    return row ? editedFieldsOf(row, this.draftOf(proposal.id, rowKey), this.baseOf(proposal.id, rowKey)) : [];
  };

  private dropDraft(id: string) {
    if (!this.state.drafts.has(id) && !this.state.discarded.has(id)) return;
    const drafts = new Map(this.state.drafts);
    const discarded = new Map(this.state.discarded);
    drafts.delete(id);
    discarded.delete(id);
    this.set({ drafts, discarded });
  }

  /** MPV-FR-LCDR: put a new draft in place. An empty draft leaves no entry. */
  private putDraft(proposal: MapPlanProposal, row: MapPlanRow, draft: RowEdits) {
    const id = rowId(proposal.id, row.key);
    const base = this.baseOf(proposal.id, row.key);
    const drafts = new Map(this.state.drafts);
    const clean = normalizeDraft(row, draft, base);
    const keep = Object.keys(draft).length > 0 && Object.keys(clean).length > 0;
    if (keep) drafts.set(id, draft);
    else drafts.delete(id);
    const discarded = new Map(this.state.discarded);
    discarded.delete(id);
    const was = editedFieldsOf(row, this.state.drafts.get(id), base).length > 0;
    const now = editedFieldsOf(row, draft, base).length > 0;
    this.set({
      drafts,
      discarded,
      ...(was !== now ? { announcement: `${rowTitle(row)}: ${now ? "edited" : "edit reverted"}` } : {}),
    });
  }

  private editableRow(discussionId: string, proposalId: string, rowKey: string) {
    const proposal = this.proposalOf(discussionId, proposalId);
    const row = proposal?.rows.find((r) => r.key === rowKey);
    if (!proposal || !row || !isEditable(row, this.state.busy.has(rowId(proposalId, rowKey)))) return null;
    return { proposal, row };
  }

  /**
   * MPV-FR-FLED / MPV-FR-LCDR: set the edit of one field. It changes the draft
   * in the tab and nothing else: no call, no comment, no agent turn.
   */
  setEdit = (discussionId: string, proposalId: string, rowKey: string, field: EditField, patch: RowEdits): void => {
    const found = this.editableRow(discussionId, proposalId, rowKey);
    if (!found || !editableFields(found.row).includes(field)) return;
    const held = this.draftOf(proposalId, rowKey) ?? {};
    const next: RowEdits = { ...held };
    for (const key of keysOfField(field)) delete next[key];
    Object.assign(next, patch);
    logInfo(["frontend"], "map plan row edited", { rowKind: found.row.kind, field });
    this.putDraft(found.proposal, found.row, next);
  };

  /** MPV-FR-EDMK: bring back the agent's value of one field. */
  revertField = (discussionId: string, proposalId: string, rowKey: string, field: EditField): void => {
    const found = this.editableRow(discussionId, proposalId, rowKey);
    const held = this.draftOf(proposalId, rowKey);
    if (!found || !held) return;
    const next: RowEdits = { ...held };
    for (const key of keysOfField(field)) delete next[key];
    logInfo(["frontend"], "map plan row edit reverted", { rowKind: found.row.kind, field });
    this.putDraft(found.proposal, found.row, next);
  };

  /** MPV-FR-EDMK: bring back every value of the agent for a row. */
  revertRow = (discussionId: string, proposalId: string, rowKey: string): void => {
    const found = this.editableRow(discussionId, proposalId, rowKey);
    if (!found || !this.draftOf(proposalId, rowKey)) return;
    logInfo(["frontend"], "map plan row edit reverted", { rowKind: found.row.kind, field: "row" });
    this.putDraft(found.proposal, found.row, {});
  };

  /** MPV-FR-EDDV: read a changed issue as it is now, once, for the values the agent did not change. */
  loadBase = (proposalId: string, row: MapPlanRow): void => {
    if (row.kind !== "modify_issue") return;
    const id = rowId(proposalId, row.key);
    if (this.state.bases.has(id)) return;
    const bases = new Map(this.state.bases);
    bases.set(id, null);
    this.state = { ...this.state, bases };
    api.readGithubPlanIssue(row.fields.number).then(
      (read) => {
        const next = new Map(this.state.bases);
        next.set(id, read.issue);
        this.set({ bases: next });
      },
      () => logWarn(["frontend"], "map plan issue could not be read for an edit", {}),
    );
  };

  /** MPV-FR-PCKR: read the lists of the pickers, once. */
  loadCatalog = (): void => {
    if (this.state.catalog !== undefined || this.catalogReading) return;
    this.catalogReading = true;
    api.readMapPlanCatalog().then(
      (catalog) => {
        this.catalogReading = false;
        this.set({ catalog });
      },
      (e) => {
        this.catalogReading = false;
        logWarn(["frontend"], "map plan catalog could not be read", { code: refusalCode(e) });
        this.set({ catalog: null });
      },
    );
  };
  private catalogReading = false;

  /**
   * MPV-FR-BCWB: retry each row that failed for a temporary cause, one after
   * the other, in proposal order. A failed retry does not stop the next one.
   * Each row is sent once. Resolves to the keys that were sent.
   */
  retryFailed = async (discussionId: string, proposalId: string): Promise<string[]> => {
    const keys =
      this.proposalOf(discussionId, proposalId)
        ?.rows.filter(isRetryable)
        .map((r) => r.key) ?? [];
    logInfo(["frontend"], "map plan failed rows retried", { rows: keys.length });
    for (const key of keys) {
      const row = this.proposalOf(discussionId, proposalId)?.rows.find((r) => r.key === key);
      if (row && isRetryable(row)) await this.decide(discussionId, proposalId, key, "retry");
    }
    return keys;
  };

  /** MPV-FR-AAFF: ask the agent that proposed to prepare the failed rows again. */
  requestReprepare = async (discussionId: string, proposalId: string): Promise<void> => {
    const id = rowId(proposalId, "");
    if (this.state.busy.has(id)) return;
    this.setBusy(id, true);
    this.setRefusal(id, null);
    logInfo(["frontend"], "map plan re-prepare requested", {});
    try {
      const answered = await api.requestMapPlanReprepare(discussionId, proposalId);
      this.replace(answered);
    } catch (e) {
      logWarn(["frontend"], "map plan re-prepare refused", { code: refusalCode(e) });
      const text = refusalText(e);
      this.setRefusal(id, text);
      showToast({ key: `map-plan-reprepare-${proposalId}`, level: "Error", title: "Re-prepare not requested", body: text, address: null });
    } finally {
      this.setBusy(id, false);
    }
  };

  /** MPV-FR-RJKZ / MPV-FR-CAQL: open the sheet of a proposal. */
  openReview = (discussionId: string, proposalId: string, auto = false): void => {
    const proposal = this.proposalOf(discussionId, proposalId);
    const selectedKey = proposal ? firstSelection(proposal, rowStatuses(proposal, this.state.busy)) : null;
    if (!auto) logInfo(["frontend"], "map plan review opened", { rows: proposal?.rows.length ?? 0 });
    this.set({ review: { discussionId, proposalId, selectedKey, ...(auto ? { auto } : {}) } });
  };

  /** MPV-FR-PBAD: close the sheet, and give the focus back to its summary row. */
  closeReview = (returnFocus = false): void => {
    const review = this.state.review;
    if (review === null) return;
    this.set({ review: null });
    if (!returnFocus) return;
    const buttons = (this.returns.get(review.proposalId) ?? []).filter((el) => el.isConnected);
    buttons[buttons.length - 1]?.focus({ preventScroll: true });
  };

  /** Select a row of the open sheet. */
  select = (rowKey: string): void => {
    const review = this.state.review;
    if (review === null || review.selectedKey === rowKey) return;
    this.set({ review: { ...review, selectedKey: rowKey } });
  };

  /** MPV-FR-CAQL: after a decision on the selected row, select the next `pending` row. */
  advanceFrom = (rowKey: string): void => {
    const review = this.state.review;
    if (review === null || review.selectedKey !== rowKey) return;
    const proposal = this.proposalOf(review.discussionId, review.proposalId);
    if (!proposal) return;
    const statuses: RowStatus[] = rowStatuses(proposal, this.state.busy);
    this.select(nextPendingKey(proposal, statuses, rowKey));
  };

  /** DBR-FR-AGIN: the active Map thread. Its proposals are read and mark the board. */
  setActiveDiscussion = (discussionId: string | null): void => {
    if (discussionId !== null) this.want(discussionId);
    if (this.state.activeDiscussionId !== discussionId) this.set({ activeDiscussionId: discussionId });
  };

  /** DBR-FR-AGIN / DBR-FR-WKNI: the proposals of the active thread and the one under review. */
  boardProposals = (): MapPlanProposal[] => {
    const out = [...(this.state.proposals.get(this.state.activeDiscussionId ?? "") ?? [])];
    const review = this.state.review;
    if (review) {
      const reviewed = this.proposalOf(review.discussionId, review.proposalId);
      if (reviewed && !out.some((p) => p.id === reviewed.id)) out.push(reviewed);
    }
    return out;
  };

  /** DBR-FR-PMGS: the item id of the row the sheet selects, or null. */
  reviewedItemId = (): string | null => {
    const review = this.state.review;
    if (!review || review.selectedKey === null) return null;
    const proposal = this.proposalOf(review.discussionId, review.proposalId);
    const row = proposal?.rows.find((r) => r.key === review.selectedKey);
    return proposal && row ? rowItemId(proposal.id, row) : null;
  };

  /** MPV-FR-AAFF: note the handle of the agent that recorded a proposal. */
  noteProposer = (proposalId: string, handle: string): void => {
    if (this.state.proposers.get(proposalId) === handle) return;
    const proposers = new Map(this.state.proposers);
    proposers.set(proposalId, handle);
    this.set({ proposers });
  };

  /**
   * MPV-FR-PBAD: an element that takes the focus back when the sheet of a
   * proposal closes. Each comment that names the proposal holds one, and the
   * newest one takes the focus. The answer takes the element back.
   */
  registerReturn = (proposalId: string, element: HTMLElement): (() => void) => {
    this.returns.set(proposalId, [...(this.returns.get(proposalId) ?? []), element]);
    return () => {
      const left = (this.returns.get(proposalId) ?? []).filter((el) => el !== element);
      if (left.length > 0) this.returns.set(proposalId, left);
      else this.returns.delete(proposalId);
    };
  };
}
