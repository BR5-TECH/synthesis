/**
 * The GitHub plan of the Delivery lens (`MDL-map-delivery-lens.md`
 * MDL-FR-XJBV .. MDL-FR-HNLP): the last answer of `"load github delivery plan
 * (refresh)"` and of `"apply github delivery edit (edit)"`, the edits on their
 * way to GitHub, and the errors to show on the items.
 *
 * It lives in the map session and not in the lens, so an edit that is pending
 * when the Map tab unmounts still lands, and the next mount shows the plan at
 * once (SMP-FR-QNUH, the cached plan of the MDL NFR).
 */
import { applyGithubDeliveryEdit, loadGithubDeliveryPlan } from "../../api/delivery";
import { errorLogCode } from "../../errorLogCode";
import { logInfo, logWarn } from "../../logging";
import type {
  DeliveryError,
  GithubDeliveryEdit,
  GithubDeliveryPlan,
  GithubEditAnswer,
  TrackerFacts,
} from "../../types/delivery";
import { deliveryErrorMessage } from "../deliveryErrors";
import { factoryErrorMessage } from "../factoryErrors";
import { parseFlowDocument, removeItem, type FlowDocument } from "../flowDocument";
import { dismissToast, showToast } from "../toasts";
import {
  FIELD_WORDS,
  membersOf,
  patchedFacts,
  propertyKey,
  propertyOf,
  seenOf,
  SET_FIELDS,
  wantedOf,
  type PropertyRef,
  type PropertyState,
  type SeenValue,
} from "./propertyEdits";

/** The two operations the plan session calls; a test replaces them. */
export interface GithubPlanOps {
  load: (refresh: boolean) => Promise<GithubDeliveryPlan>;
  apply: (edit: GithubDeliveryEdit, seen?: SeenValue) => Promise<GithubEditAnswer>;
}

const DEFAULT_OPS: GithubPlanOps = {
  load: (refresh) => loadGithubDeliveryPlan(refresh),
  apply: (edit, seen) => applyGithubDeliveryEdit(edit, seen),
};

/** MDL-FR-PUCM: one change of the canvas, as the plan binding hands it over. */
export interface GithubPlanChange {
  edits: GithubDeliveryEdit[];
  next: FlowDocument;
  itemIds: string[];
}

/** How a change shows its outcome. */
export interface ChangeOptions {
  /** A refusal stays off the items, for a caller that shows it in place (MDL-FR-PUKL). */
  quiet?: boolean;
  /** MDL-FR-YSCU: the change shows its state at this property, not at the item. */
  property?: PropertyRef;
  /** MIV-FR-EVBM: the value the author saw, where it is not the value that shows now. */
  seen?: SeenValue;
}

export type GithubPlanAnswer = { ok: true; document: FlowDocument } | { ok: false; error: string };

/** MDL-FR-HNLP: the text an item shows when it changed on GitHub. */
export const CHANGED_ON_GITHUB =
  "This item changed on GitHub, so the change was not made. The plan shows it as GitHub has it now.";

export interface GithubPlanState {
  /** The last answer, or null before the first one. */
  answer: GithubDeliveryPlan | null;
  /** The plan of the last answer. */
  doc: FlowDocument | null;
  /** MDL-FR-PUCM: the plan to render: the last answer with the pending edits applied. */
  shown: FlowDocument | null;
  /** MDL-FR-NRJM: a load is in flight. */
  loading: boolean;
  /** MDL-FR-NRJM: the error text of a load that refused with no plan to show. */
  loadError: string | null;
  /** MDL-FR-PUCM: the items with an edit pending. */
  pending: ReadonlySet<string>;
  /** MDL-FR-PUCM / MDL-FR-HNLP: the error text to show on an item. */
  itemErrors: Readonly<Record<string, string>>;
  /** MIV-FR-UBZD: the tracker facts to show: the last answer with the pending edits applied. */
  tracker: readonly TrackerFacts[];
  /** MIV-FR-UBZD .. MIV-FR-EVBM: the state of the last edit of each property, by `propertyKey`. */
  properties: Readonly<Record<string, PropertyState>>;
  /** MIV-FR-QJDF: GitHub refused a write of this token. A read of GitHub clears it. */
  writeForbidden: boolean;
}

const NO_FACTS: readonly TrackerFacts[] = [];

/** A `document` of an answer is a Flow document of version 3, as JSON (GDP contract). */
function toDocument(raw: unknown): FlowDocument | null {
  const parsed = parseFlowDocument(JSON.stringify(raw ?? {}));
  return parsed.ok ? parsed.doc : null;
}

/** The item an edit names, for its `updatedAt` (GDP-FR-GBDF). */
function itemOfEdit(edit: GithubDeliveryEdit): string | null {
  if ("itemId" in edit) return edit.itemId;
  if (edit.kind === "add_edge" || edit.kind === "remove_edge") return edit.to;
  return null;
}

interface SentChange {
  change: GithubPlanChange;
  doc: FlowDocument | null;
}

/** What the lens shows now: the item of the open view, and whether a card of an item is on the map. */
export interface OnScreen {
  item: string | null;
  card: (itemId: string) => boolean;
}

export const NOTHING_SHOWS: OnScreen = { item: null, card: () => false };

const toastKey = (property: PropertyRef) => `github-property:${propertyKey(property)}`;

export class GithubPlanSession {
  private state: GithubPlanState = {
    answer: null,
    doc: null,
    shown: null,
    loading: false,
    loadError: null,
    pending: new Set(),
    itemErrors: {},
    tracker: NO_FACTS,
    properties: {},
    writeForbidden: false,
  };
  /** The last change of each property, for the answer to a conflict. */
  private lastChanges = new Map<string, SentChange>();
  /** MIV-FR-YFKK: the changes of each property that failed, for Retry. A set can hold more than one. */
  private failures = new Map<string, { changes: SentChange[]; message: string }>();
  /** MIV-FR-YFKK: where a failure can show: the open item, and the status on the cards. */
  private onScreen: OnScreen = NOTHING_SHOWS;
  private saves = 0;
  private listeners = new Set<() => void>();
  private version = 0;
  /** MDL-FR-LZIE: the order the requests went out in; a newer answer wins. */
  private issued = 0;
  private applied = 0;
  private loadsInFlight = 0;
  /** MDL-FR-XWGP: the changes go to the backend one by one, in order. */
  private tail: Promise<unknown> = Promise.resolve();
  private queued = 0;
  /** MDL-FR-PUCM: the changes not answered yet, in the order they were made. */
  private waiting: GithubPlanChange[] = [];
  private pendingCount = new Map<string, number>();
  private started = false;

  constructor(
    /** DMS-FR-DMWD: the node id of the GitHub Project the plan is of. */
    readonly projectNodeId: string,
    private readonly ops: GithubPlanOps = DEFAULT_OPS,
  ) {}

  subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  };

  getVersion = (): number => this.version;

  snapshot = (): GithubPlanState => this.state;

  private set(patch: Partial<GithubPlanState>): void {
    this.state = { ...this.state, ...patch };
    this.version += 1;
    for (const listener of [...this.listeners]) listener();
  }

  /**
   * MDL-FR-LZIE: the first render loads with `refresh` false, and then with
   * `refresh` true. A session that has started loads nothing more here.
   */
  start = (): void => {
    if (this.started) return;
    this.started = true;
    // The loading state holds through both loads, so a cache miss of the first
    // does not show the error state before the second answers.
    this.loadsInFlight += 1;
    this.set({ loading: true });
    void this.load(false)
      .then(() => this.load(true))
      .finally(() => {
        this.loadsInFlight -= 1;
        if (this.loadsInFlight === 0) this.set({ loading: false });
      });
  };

  /** MDL-FR-LZIE: true once `start` ran, also when every load of it refused. */
  hasStarted = (): boolean => this.started;

  /**
   * MDL-FR-LZIE / MDL-FR-NRJM: one load. A newer answer replaces an older one.
   *
   * MDL-FR-PUCM: a load asked for while edits are on their way goes out only
   * after the last of them answered. A load sent before an edit wrote could
   * otherwise answer after that edit, and its newer order would replace the
   * plan of the edit with the plan from before it.
   */
  load = async (refresh: boolean): Promise<boolean> => {
    this.loadsInFlight += 1;
    if (!this.state.loading) this.set({ loading: true });
    let seq = 0;
    try {
      while (this.queued > 0) await this.tail;
      seq = ++this.issued;
      const answer = await this.ops.load(refresh);
      if (seq <= this.applied) return true;
      this.accept(answer, seq);
      if (refresh && !answer.stale && this.state.writeForbidden) this.allowWrites();
      logInfo(["frontend", "remote"], "github delivery plan loaded", {
        refresh,
        items: this.state.doc?.items.length ?? 0,
        stale: answer.stale,
      });
      return true;
    } catch (e) {
      logWarn(["frontend", "remote"], "github delivery plan load refused", {
        refresh,
        code: errorLogCode(e),
      });
      if (seq > this.applied && this.state.answer === null) {
        this.set({ loadError: deliveryErrorMessage(e) });
      }
      return false;
    } finally {
      this.loadsInFlight -= 1;
      if (this.loadsInFlight === 0) this.set({ loading: false });
    }
  };

  /** MIV-FR-QJDF: a read of GitHub gives the controls back, and takes the refusals away. */
  private allowWrites(): void {
    const properties = Object.fromEntries(
      Object.entries(this.state.properties).filter(([, state]) => state.phase !== "forbidden"),
    );
    this.set({ writeForbidden: false, properties });
  }

  /** The lens tells what it shows, so a failure that nothing shows becomes a toast. */
  showing = (onScreen: OnScreen): void => {
    this.onScreen = onScreen;
  };

  /**
   * MIV-FR-YFKK: a new change takes the place of the refused changes of its
   * property. In a set it takes the place of those that touch the same members.
   */
  private forgetFailures(property: PropertyRef, change: GithubPlanChange): void {
    dismissToast(toastKey(property));
    const key = propertyKey(property);
    const held = this.failures.get(key);
    if (!held) return;
    const members = new Set(change.edits.flatMap(membersOf));
    const kept = SET_FIELDS.has(property.field)
      ? held.changes.filter((c) => !c.change.edits.flatMap(membersOf).some((m) => members.has(m)))
      : [];
    if (kept.length > 0) this.failures.set(key, { ...held, changes: kept });
    else this.failures.delete(key);
  }

  /** MIV-FR-YFKK: say a failure that no surface shows. */
  private sayUnseen(property: PropertyRef, body: string, retry: boolean): void {
    const { item, card } = this.onScreen;
    if (item === property.itemId || (property.field === "status" && card(property.itemId))) return;
    const name = this.state.doc?.items.find((i) => i.id === property.itemId)?.name ?? "";
    showToast(
      {
        key: toastKey(property),
        level: "Error",
        title: `The ${FIELD_WORDS[property.field]} of ${name || "an item"} ${/s$/.test(FIELD_WORDS[property.field]) && property.field !== "status" ? "are" : "is"} not saved`,
        body,
        address: null,
        ...(retry ? { link: { label: "Retry", onActivate: () => this.sendAgain(property) } } : {}),
      },
      { priority: true },
    );
  }

  /** MDL-FR-NRJM: Retry of the error state. */
  retry = (): Promise<boolean> => {
    this.set({ loadError: null });
    return this.load(true);
  };

  private accept(answer: GithubDeliveryPlan, seq: number): void {
    const doc = toDocument(answer.document);
    if (!doc) {
      logWarn(["frontend", "remote"], "github delivery plan answer is not a plan", {});
      return;
    }
    this.applied = seq;
    this.set({
      answer,
      tracker: this.factsNow(answer),
      doc,
      loadError: null,
      // MDL-FR-PUCM: while edits are pending, the plan they give stays shown.
      ...(this.queued === 0 ? { shown: doc } : {}),
    });
  }

  /**
   * GDP-FR-GBDF: an edit names the `updated_at` the tracker holds now. It is
   * filled when the edit goes out, from the newest answer, so an edit that
   * follows another edit of the same item does not name a value that the first
   * edit made old.
   */
  private fresh(edit: GithubDeliveryEdit): GithubDeliveryEdit {
    if (!("updatedAt" in edit)) return edit;
    const id = itemOfEdit(edit);
    const now = id ? this.state.answer?.tracker.find((t) => t.itemId === id)?.updatedAt : undefined;
    return now ? { ...edit, updatedAt: now } : edit;
  }

  /** The facts of `answer` with each change that is not answered yet. */
  private factsNow(answer: GithubDeliveryPlan | null = this.state.answer): readonly TrackerFacts[] {
    if (!answer) return NO_FACTS;
    const edits = this.waiting.flatMap((c) => c.edits);
    if (edits.length === 0) return answer.tracker;
    return answer.tracker.map((facts) => edits.reduce(patchedFacts, facts));
  }

  private setProperty(ref: PropertyRef, state: PropertyState | null): void {
    const { [propertyKey(ref)]: _old, ...rest } = this.state.properties;
    this.set({ properties: state === null ? rest : { ...rest, [propertyKey(ref)]: state } });
  }

  /** Whether a later change of the same property is on its way. */
  private changesAgain(ref: PropertyRef, change: GithubPlanChange): boolean {
    const key = propertyKey(ref);
    return this.waiting.some(
      (c) => c !== change && c.edits.some((e) => propertyKey(propertyOf(e) ?? { itemId: "", field: "title" }) === key),
    );
  }

  private mark(ids: readonly string[], delta: 1 | -1): void {
    for (const id of ids) {
      const n = (this.pendingCount.get(id) ?? 0) + delta;
      if (n > 0) this.pendingCount.set(id, n);
      else this.pendingCount.delete(id);
    }
  }

  /**
   * MDL-FR-PUCM / MDL-FR-XWGP / MDL-FR-HNLP: render a change at once, send its
   * edits after every change made before it, and answer with the plan or the
   * refusal. `quiet` keeps a refusal off the items, for a caller that shows it
   * in place (MDL-FR-PUKL).
   */
  change = (change: GithubPlanChange, options: ChangeOptions = {}): Promise<GithubPlanAnswer> => {
    const { property } = options;
    // GDP-FR-GBDF: what the author sees when they make the change.
    const seen = property
      ? change.edits.map((e) => {
          const facts = this.state.tracker.find((t) => t.itemId === property.itemId);
          const own = seenOf(e, this.state.shown, facts);
          return own && (options.seen ?? own);
        })
      : [];
    if (property) {
      this.lastChanges.set(propertyKey(property), { change, doc: this.state.doc });
      this.forgetFailures(property, change);
    }
    this.queued += 1;
    this.waiting.push(change);
    this.mark(change.itemIds, 1);
    const itemErrors = { ...this.state.itemErrors };
    for (const id of change.itemIds) delete itemErrors[id];
    this.set({
      shown: change.next,
      pending: new Set(this.pendingCount.keys()),
      itemErrors,
      tracker: this.factsNow(),
    });
    if (property) this.setProperty(property, { phase: "saving" });

    const run = async (): Promise<GithubPlanAnswer> => {
      let notice: string | undefined;
      for (const [at, raw] of change.edits.entries()) {
        const edit = this.fresh(raw);
        const seq = ++this.issued;
        try {
          const answer = await (seen[at] ? this.ops.apply(edit, seen[at]) : this.ops.apply(edit));
          const { approvalError, ...plan } = answer;
          if (approvalError) {
            logWarn(["frontend", "remote"], "status saved and item not approved", { code: approvalError.code });
            notice = `The status is saved. The item is not approved: ${factoryErrorMessage(approvalError)}`;
          }
          if (seq > this.applied) this.accept(plan, seq);
        } catch (e) {
          return this.refused(change, edit, e, options);
        }
      }
      logInfo(["frontend", "remote"], "github delivery edit applied", {
        kinds: change.edits.map((e) => e.kind).join(","),
      });
      if (property && !this.changesAgain(property, change)) {
        // MIV-FR-YFKK: an earlier change of the same set failed after this one was made.
        const failure = this.failures.get(propertyKey(property));
        if (failure) this.setProperty(property, { phase: "failed", message: failure.message });
        else this.setProperty(property, { phase: "saved", nonce: ++this.saves, ...(notice ? { notice } : {}) });
      }
      return { ok: true, document: this.state.doc ?? change.next };
    };

    const done = this.tail.then(run).finally(() => {
      this.queued -= 1;
      this.waiting = this.waiting.filter((c) => c !== change);
      this.mark(change.itemIds, -1);
      this.set({
        pending: new Set(this.pendingCount.keys()),
        tracker: this.factsNow(),
        ...(this.queued === 0 ? { shown: this.state.doc } : {}),
      });
    });
    this.tail = done.catch(() => undefined);
    return done;
  };

  private refused(
    change: GithubPlanChange,
    edit: GithubDeliveryEdit,
    e: unknown,
    options: ChangeOptions,
  ): GithubPlanAnswer {
    const code = errorLogCode(e);
    logWarn(["frontend", "remote"], "github delivery edit refused", { kind: edit.kind, code });
    const text = code === "changed_on_tracker" ? CHANGED_ON_GITHUB : deliveryErrorMessage(e);
    // MDL-FR-PUCM: a refusal restores the plan of the last answer. A change
    // made after it and not answered yet stays shown until it answers.
    const later = this.waiting.filter((c) => c !== change);
    this.set({ shown: later.length > 0 ? later[later.length - 1].next : this.state.doc });
    const { property } = options;
    if (property) {
      // MDL-FR-YSCU: the outcome shows at the property.
      const conflict = (e as Partial<DeliveryError> | null)?.conflict;
      if (code === "github_write_forbidden") {
        this.setProperty(property, { phase: "forbidden" });
        this.set({ writeForbidden: true });
        this.sayUnseen(property, "The token cannot write to GitHub.", false);
      } else if (conflict) {
        this.setProperty(property, { phase: "conflict", current: conflict.current, wanted: wantedOf(edit) });
        this.sayUnseen(property, "GitHub has another value. Open the item to choose one.", false);
      } else {
        const key = propertyKey(property);
        const held = SET_FIELDS.has(property.field) ? (this.failures.get(key)?.changes ?? []) : [];
        // A later change of a property with one value takes the place of this one.
        if (SET_FIELDS.has(property.field) || !this.changesAgain(property, change)) {
          this.failures.set(key, { changes: [...held, { change, doc: this.state.doc }], message: text });
        }
        this.sayUnseen(property, text, true);
        this.setProperty(property, { phase: "failed", message: text });
      }
    } else if (!options.quiet) {
      const doc = this.state.doc;
      const shownOn = change.itemIds.filter((id) => doc?.items.some((i) => i.id === id));
      if (shownOn.length > 0) {
        const itemErrors = { ...this.state.itemErrors };
        for (const id of shownOn) itemErrors[id] = text;
        this.set({ itemErrors });
      } else {
        // The item the change made is not in the plan to carry the error.
        showToast(
          { key: "github-delivery-edit", level: "Error", title: "Change not made", body: text, address: null },
          { priority: true },
        );
      }
    }
    // MDL-FR-HNLP: the plan is read again, and the edit is not applied again.
    // An edit of one property left the value of the tracker in the read cache.
    if (code === "changed_on_tracker") void this.load(!property);
    // GDP-FR-MSVS: the writes a partial edit made stay, so the plan shows them.
    if (code === "partial_edit") void this.load(false);
    return { ok: false, error: text };
  }

  /**
   * MIV-FR-UBZD: change one property of an issue that the plan document does
   * not hold: its status, its labels, its assignees, or its milestone.
   */
  changeFacts = (edit: GithubDeliveryEdit, options: Pick<ChangeOptions, "seen"> = {}): Promise<GithubPlanAnswer> | null => {
    const property = propertyOf(edit);
    const next = this.state.shown;
    if (!property || !next) return null;
    return this.change({ edits: [edit], next, itemIds: [property.itemId] }, { ...options, property });
  };

  /**
   * MIV-FR-YFKK / MIV-FR-EVBM: send the last change of a property again. After
   * a conflict it names the value of the tracker as the value seen.
   */
  sendAgain = (property: PropertyRef): void => {
    const key = propertyKey(property);
    const state = this.state.properties[key];
    const last = this.lastChanges.get(key);
    if (state?.phase === "failed") {
      const refused = this.failures.get(key)?.changes ?? [];
      this.failures.delete(key);
      for (const failed of refused) this.sendChange(failed, property, {});
    } else if (state?.phase === "conflict" && last) {
      this.sendChange(last, property, { seen: { value: state.current } });
    }
  };

  private sendChange(sent: SentChange, property: PropertyRef, options: Pick<ChangeOptions, "seen">): void {
    const shown = this.state.shown;
    if (!shown) return;
    // The plan to show at once is the plan of that change only while no other answer came.
    const next = sent.doc === this.state.doc ? sent.change.next : shown;
    void this.change({ ...sent.change, next }, { property, ...options });
  }

  /** MIV-FR-EVBM: keep the value of the tracker, and drop the change. */
  keepTracker = (property: PropertyRef): void => this.setProperty(property, null);

  /** MDL-FR-XQGD: the removal the author chose in the remove dialog. */
  remove = (
    itemId: string,
    mode: "remove_from_board" | "close_not_planned",
  ): Promise<GithubPlanAnswer> | null => {
    const base = this.state.shown;
    if (!base) return null;
    const updatedAt = this.state.answer?.tracker.find((t) => t.itemId === itemId)?.updatedAt ?? "";
    return this.change({
      edits: [{ kind: "remove_item", itemId, mode, updatedAt }],
      next: removeItem(base, itemId),
      itemIds: [itemId],
    });
  };

  /** MDL-FR-PUKL: add an issue that exists on GitHub into a container or the top level. */
  addExistingIssue = (number: number, containerId: string | null): Promise<GithubPlanAnswer> | null => {
    const base = this.state.shown;
    if (!base) return null;
    return this.change(
      {
        edits: [{ kind: "add_existing_issue", number, containerId }],
        next: base,
        itemIds: containerId ? [containerId] : [],
      },
      { quiet: true },
    );
  };

  /** Clear the error an item shows, for example when the author dismisses it. */
  clearItemError = (itemId: string): void => {
    if (!(itemId in this.state.itemErrors)) return;
    const itemErrors = { ...this.state.itemErrors };
    delete itemErrors[itemId];
    this.set({ itemErrors });
  };
}
