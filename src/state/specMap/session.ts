/**
 * The map session of the Map tab (`SMP-specification-map.md` SMP-FR-QNUH).
 *
 * The viewport renders only the active tab, so the Map tab unmounts on every
 * switch. What the author built up — the active lens, the loaded index, the
 * selection, the view, the focus, the toggles, and the state of the Delivery
 * lens — lives here, in a store the shell owns, and outlives every mount.
 *
 * Held in memory. A project or worktree switch clears it (SMP-FR-MEZK), and
 * closing the tab resets only the views (SMP-FR-BXAP). The lens, the toggles,
 * the docked inspector, and the Discussion column are also saved per project,
 * and a new session starts from the saved values (SMP-FR-JVCU, `savedView.ts`).
 */
import { specMapOps, type SpecMapOps } from "../../api/specMap";
import { logDebug, logError, logInfo, logWarn } from "../../logging";
import type { OpenSpecFailure } from "../../types";
import type { DeliverySource } from "../../types/delivery";
import type { Discussion, MapNodeRef } from "../../types";
import { hasNotice, toOpenSpecFailure } from "../openspec/failureNotice";
import { cycleRatio, type SplitRatio } from "../../components/DraftDiscussion/ratio";
import {
  initialDiscussionState,
  latestWholeMapThread,
  sameMapNode,
  type MapDiscussionState,
} from "./discussion";
import { initialIssueColumns, type IssueColumnsState } from "./issueColumns";
import { loadLayoutPreferences } from "../layoutPreferences";
import type { MapViewPreferences } from "../../types";
import { persistMapView, savedFlag, savedLens, type MapViewField } from "./savedView";
import { buildTree, refExists, type TreeIndex } from "./tree";
import { isOpenSpecIndex, type MapRef, type SpecificationIndex } from "./types";

export interface MapView {
  level: number;
  scale: number;
  tx: number;
  ty: number;
  /** SMZ-FR-NUOB: false until the author pans or zooms. */
  touched: boolean;
}

export const INITIAL_VIEW: MapView = Object.freeze({
  level: 0,
  scale: 0.8,
  tx: 0,
  ty: 0,
  touched: false,
});

/** A request to show a node at its own level and centre it, consumed by the canvas. */
export interface ZoomRequest {
  ref: MapRef;
  nonce: number;
  /** SMI-FR-QCUC: show the last level, whatever the depth of the node. */
  lastLevel?: boolean;
}

/** SMP-FR-TKUS: the two lenses of the Map tab. */
export type MapLens = "delivery" | "specifications";

/**
 * SMP-FR-QNUH / SMP-FR-RNLH: what the Delivery lens (`MDL-map-delivery-lens.md`)
 * keeps in the session. The lens owns both shapes. `data` holds the last
 * delivery plan answer and the selection, and stays when the tab closes.
 * `view` holds the pan and the zoom, and a tab close resets it to null
 * (SMP-FR-BXAP).
 */
export interface DeliveryLensSlot {
  data: unknown;
  view: unknown;
}

const EMPTY_DELIVERY_SLOT: DeliveryLensSlot = Object.freeze({ data: null, view: null });

/**
 * SMP-FR-KBXW: the code a load failed with. The backend rejects with an
 * `OpenSpecFailure` (OFP-FR-QLQJ); a string code, or `code: detail`, reads
 * as its code.
 */
export function loadFailureCode(error: unknown): string {
  return toOpenSpecFailure(error).code;
}

export type LoadStatus = "idle" | "loading" | "ready" | "error";

export interface SpecMapState {
  /** SMP-FR-TKUS: the active lens, or null until the default lens is known. */
  lens: MapLens | null;
  /** SMP-FR-TKUS / SDL-FR-CKAA: the last `"get delivery source"` answer, or null. */
  deliverySource: DeliverySource | null;
  /** SMP-FR-RNLH: the state of the Delivery lens. */
  delivery: DeliveryLensSlot;
  status: LoadStatus;
  /** SMP-FR-KBXW: the code of the load that failed, or null. */
  errorCode: string | null;
  /** SMP-FR-KBXW: the OpenSpec failure of that load, for its notice, or null. */
  errorFailure: OpenSpecFailure | null;
  index: SpecificationIndex | null;
  view: MapView;
  focusId: string | null;
  selection: MapRef | null;
  showDeps: boolean;
  gapsOnly: boolean;
  /** SMI-FR-QWOP: null until the author opens or closes it; the window width decides then. */
  inspectorOpen: boolean | null;
  /**
   * SMP-FR-JVCU: whether the saved view keeps the docked inspector open, or
   * null where nothing is saved. It applies only while the inspector docks
   * (SMI-FR-QWOP), and `inspectorOpen` wins over it.
   */
  savedInspectorOpen: boolean | null;
  /** SMI-FR-PRSL: a spec path that arrived before the index loaded. */
  pendingPath: string | null;
  zoom: ZoomRequest | null;
  /** SDL-FR-KXCY: the **unplanned** toggle. */
  unplanned: boolean;
  /**
   * MDL-FR-JIKK / SDL-FR-MCGI: a delivery item the Delivery lens selects,
   * reveals, and centres, consumed by the lens.
   */
  deliveryReveal: { itemId: string; nonce: number } | null;
  /** SDL-FR-CFHH: a task the Delivery lens adds, consumed by the lens. */
  planWork: { name: string; references: string[]; nonce: number } | null;
  /**
   * WQU-FR-HFMJ: an item of one kind that the Delivery lens adds under a
   * milestone, or at the top level, consumed by the lens.
   */
  planAdd: { parentId: string | null; kind: "feature" | "task" | "defect"; nonce: number } | null;
  /** SMP-FR-AUFA: the visibility, the split, and the thread of the Discussion column. */
  discussion: MapDiscussionState;
  /** MIV-FR-QVSU / MIV-FR-BYHD: the two side columns of the issue view. */
  issueColumns: IssueColumnsState;
  /** SMP-FR-VCEU: a thread that a route revealed, until its column has looked for its item. */
  threadReveal: { threadId: string; nonce: number } | null;
  /**
   * SMP-FR-VCEU: an item whose issue view opens with a thread, consumed by the
   * lens. A null item closes the open view, because the Map column shows the thread.
   */
  issueReveal: { itemId: string | null; threadId: string; nonce: number } | null;
  /**
   * SMP-FR-DUUU: the item or milestone selected on the canvas of the Delivery
   * lens, as a node reference. The lens sets it, and the **Use selected node**
   * control of the Discussion column reads it.
   */
  deliveryNode: MapNodeRef | null;
}

function initialState(): SpecMapState {
  return {
    lens: null,
    deliverySource: null,
    delivery: EMPTY_DELIVERY_SLOT,
    status: "idle",
    errorCode: null,
    errorFailure: null,
    index: null,
    view: INITIAL_VIEW,
    focusId: null,
    selection: null,
    // SME-FR-OKUH / SMN-FR-HLDQ: the two defaults.
    showDeps: true,
    gapsOnly: false,
    inspectorOpen: null,
    savedInspectorOpen: null,
    pendingPath: null,
    zoom: null,
    unplanned: false,
    deliveryReveal: null,
    planWork: null,
    planAdd: null,
    discussion: initialDiscussionState(),
    issueColumns: initialIssueColumns(),
    threadReveal: null,
    issueReveal: null,
    deliveryNode: null,
  };
}

/** Two answers of `"get delivery source"` that resolve the same source. */
function sameSource(a: DeliverySource | null, b: DeliverySource | null): boolean {
  if (a === b) return true;
  if (!a || !b) return false;
  return JSON.stringify(a) === JSON.stringify(b);
}

export class SpecMapSessionStore {
  private state: SpecMapState = initialState();
  private listeners = new Set<() => void>();
  private version = 0;
  private nonce = 0;
  /** Bumped by `clear`, so a load that outlives its session lands nowhere. */
  private generation = 0;
  private treeCache: TreeIndex | null = null;
  /** SMP-FR-TKUS: true while the default lens is asked for. */
  private loadingAgain = false;
  private decidingLens = false;
  /** MDL-FR-YTAP: a source read in flight, and whether another is due after it. */
  private resolving: Promise<void> | null = null;
  private resolveAgain = false;
  /**
   * SMP-FR-SWUL: whether the Delivery lens holds unsaved Flow changes. It has
   * listeners of its own, so the shell re-renders for this flag and not for
   * each pan or selection of the map.
   */
  private deliveryDirtyFlag = false;
  private dirtyListeners = new Set<() => void>();
  private deliverySaveHandler: (() => Promise<void>) | null = null;
  /** SMP-FR-JVCU: the project the saved view belongs to. `null` stores nothing. */
  private viewProject: string | null = null;
  /** SMP-FR-JVCU: the read of the saved view for one session. */
  private savedRead: { generation: number; read: Promise<void> } | null = null;
  /** SMP-FR-JVCU: the saved fields changed in this session. A late read keeps them. */
  private touched = new Set<MapViewField>();
  /** SMP-FR-JVCU: changes made before the project was known, stored once it is. */
  private unsavedFields: MapViewPreferences = {};

  constructor(private readonly ops: SpecMapOps = specMapOps) {}

  subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  };

  getVersion = (): number => this.version;

  snapshot = (): SpecMapState => this.state;

  /** The lookups over the current index, or null before it loads. */
  tree = (): TreeIndex | null => {
    const { index } = this.state;
    if (!index) return null;
    if (this.treeCache?.index !== index) this.treeCache = buildTree(index);
    return this.treeCache;
  };

  /**
   * Apply a change. `save` false marks a change that is no choice of the
   * author: the default lens, or a value read from the saved view.
   */
  private set(patch: Partial<SpecMapState>, save = true): void {
    const before = this.state;
    this.state = { ...this.state, ...patch };
    this.version += 1;
    for (const listener of [...this.listeners]) listener();
    if (save) this.saveView(before);
  }

  /** SMP-FR-JVCU: record and store the saved fields that this change changed. */
  private saveView(before: SpecMapState): void {
    const after = this.state;
    const fields: MapViewPreferences = {};
    if (after.lens !== before.lens && after.lens !== null) fields.lens = after.lens;
    if (after.showDeps !== before.showDeps) fields.showDeps = after.showDeps;
    if (after.gapsOnly !== before.gapsOnly) fields.gapsOnly = after.gapsOnly;
    if (after.unplanned !== before.unplanned) fields.unplanned = after.unplanned;
    if (after.discussion.visible !== before.discussion.visible) {
      fields.discussionHidden = !after.discussion.visible;
    }
    const [cols, was] = [after.issueColumns, before.issueColumns];
    if (cols.properties !== was.properties) fields.issuePropertiesHidden = !cols.properties;
    if (cols.discussion !== was.discussion) fields.issueDiscussionShown = cols.discussion;
    this.saveFields(fields);
  }

  private saveFields(fields: MapViewPreferences): void {
    const names = Object.keys(fields) as MapViewField[];
    if (names.length === 0) return;
    for (const name of names) this.touched.add(name);
    if (this.viewProject !== null) persistMapView(this.viewProject, fields);
    else this.unsavedFields = { ...this.unsavedFields, ...fields };
  }

  /**
   * SMP-FR-JVCU: read the saved view of `projectKey` once per session, and
   * apply each saved value the author did not change meanwhile. Until this
   * runs, the session stores nothing.
   */
  restoreSavedView = (projectKey: string): Promise<void> => {
    if (this.savedRead?.generation === this.generation) return this.savedRead.read;
    const generation = this.generation;
    this.viewProject = projectKey;
    if (Object.keys(this.unsavedFields).length > 0) {
      persistMapView(projectKey, this.unsavedFields);
      this.unsavedFields = {};
    }
    const read = loadLayoutPreferences(projectKey).then(
      (prefs) => {
        if (generation !== this.generation) return;
        this.applySavedView(prefs.mapView ?? null);
      },
      (error: unknown) => {
        logWarn(["frontend"], "the saved map view could not be read", {
          error: error instanceof Error ? error.name : typeof error,
        });
      },
    );
    this.savedRead = { generation, read };
    return read;
  };

  private applySavedView(view: MapViewPreferences | null): void {
    if (!view) return;
    const patch: Partial<SpecMapState> = {};
    const free = (field: MapViewField) => !this.touched.has(field);
    const lens = savedLens(view.lens);
    // SMP-FR-TKUS: a saved lens wins over the default. A lens a route or the
    // author already chose stays.
    if (lens !== undefined && this.state.lens === null) patch.lens = lens;
    const showDeps = savedFlag(view.showDeps);
    if (showDeps !== undefined && free("showDeps")) patch.showDeps = showDeps;
    const gapsOnly = savedFlag(view.gapsOnly);
    if (gapsOnly !== undefined && free("gapsOnly")) patch.gapsOnly = gapsOnly;
    const unplanned = savedFlag(view.unplanned);
    if (unplanned !== undefined && free("unplanned")) patch.unplanned = unplanned;
    // SDL-FR-VUQH: the two toggles are never on together.
    if ((patch.gapsOnly ?? this.state.gapsOnly) && (patch.unplanned ?? this.state.unplanned)) {
      if (patch.unplanned) patch.unplanned = false;
      else patch.gapsOnly = false;
    }
    const inspectorOpen = savedFlag(view.inspectorOpen);
    if (inspectorOpen !== undefined) patch.savedInspectorOpen = inspectorOpen;
    const hidden = savedFlag(view.discussionHidden);
    // SMP-FR-WNLR: the column shows unless the saved view hides it.
    if (hidden !== undefined && free("discussionHidden")) {
      patch.discussion = { ...this.state.discussion, visible: !hidden };
    }
    const noProperties = savedFlag(view.issuePropertiesHidden);
    const issueTalk = savedFlag(view.issueDiscussionShown);
    const columns = {
      ...(noProperties !== undefined && free("issuePropertiesHidden") ? { properties: !noProperties } : {}),
      ...(issueTalk !== undefined && free("issueDiscussionShown") ? { discussion: issueTalk } : {}),
    };
    if (Object.keys(columns).length > 0) patch.issueColumns = { ...this.state.issueColumns, ...columns };
    if (Object.keys(patch).length === 0) return;
    logDebug(["frontend"], "the saved map view applies", {
      lens: patch.lens ?? "",
      fields: Object.keys(patch).join(","),
    });
    this.set(patch, false);
  }

  /**
   * SMP-FR-TKUS: on the first render of a map session, show Specifications
   * where the project has no plan and has an OpenSpec index, or an index that
   * could not be read, and Delivery otherwise. A lens the author chose while
   * the answers were in flight stays.
   */
  decideLens = async (): Promise<void> => {
    if (this.state.lens !== null || this.decidingLens) return;
    this.decidingLens = true;
    const generation = this.generation;
    try {
      // SMP-FR-JVCU: a saved lens wins over the default, so its read comes
      // first. The source is still read: the lenses show what it plans.
      if (this.savedRead?.generation === generation) await this.savedRead.read;
      if (generation !== this.generation) return;
      const source = await this.ops.getDeliverySource();
      if (generation !== this.generation) return;
      let lens: MapLens = "delivery";
      if (source.kind === "none") {
        await this.load();
        if (generation !== this.generation) return;
        const { status, index } = this.state;
        if (status === "error" || (index && index.source !== "none")) lens = "specifications";
      }
      logInfo(["frontend"], "map tab chose its default lens", {
        sourceKind: source.kind,
        lens: this.state.lens ?? lens,
      });
      this.set({ deliverySource: source, lens: this.state.lens ?? lens }, false);
    } catch (e) {
      if (generation !== this.generation) return;
      logWarn(["frontend"], "the delivery source of the map could not be read", {
        reason: e instanceof Error ? e.name : typeof e,
      });
      if (this.state.lens === null) this.set({ lens: "delivery" }, false);
    } finally {
      if (generation === this.generation) this.decidingLens = false;
    }
  };

  /** SMP-FR-TKUS / SMP-FR-RNLH: switch the lens. The other lens keeps its state. */
  setLens = (lens: MapLens): void => {
    if (this.state.lens === lens) return;
    logInfo(["frontend"], "map tab switched its lens", { lens });
    this.set({ lens });
  };

  /**
   * SMP-FR-RNLH: the data of the Delivery lens, made on first use. Making it
   * is no change a reader sees, so it notifies nobody and is safe in a render.
   */
  ensureDeliveryData = <T>(is: (data: unknown) => data is T, make: () => T): T => {
    const data = this.state.delivery.data;
    if (is(data)) return data;
    const made = make();
    this.state = { ...this.state, delivery: { ...this.state.delivery, data: made } };
    return made;
  };

  /**
   * SMP-FR-RNLH: keep the view of the Delivery lens's canvas for its next
   * mount. Only that mount reads it, so a pan notifies nobody.
   */
  keepDeliveryView = (view: unknown): void => {
    this.state = { ...this.state, delivery: { ...this.state.delivery, view } };
  };

  /** SMP-FR-RNLH: replace a part of the state of the Delivery lens. */
  setDeliveryState = (patch: Partial<DeliveryLensSlot>): void => {
    this.set({ delivery: { ...this.state.delivery, ...patch } });
  };

  /** SDL-FR-CKAA: record a later `"get delivery source"` answer. The lens does not change. */
  setDeliverySource = (source: DeliverySource | null): void => {
    if (sameSource(this.state.deliverySource, source)) return;
    this.set({ deliverySource: source });
  };

  /**
   * MDL-FR-YTAP: read the delivery source again and record it.
   * A call while a read is in flight makes one more read after it, so the
   * newest answer is the one kept. A failed read keeps the last answer.
   */
  resolveDeliverySource = (): Promise<void> => {
    if (this.resolving) {
      this.resolveAgain = true;
      return this.resolving;
    }
    const generation = this.generation;
    const run = async (): Promise<void> => {
      do {
        this.resolveAgain = false;
        try {
          const source = await this.ops.getDeliverySource();
          if (generation !== this.generation) return;
          if (source && typeof source === "object" && "kind" in source) this.setDeliverySource(source);
        } catch (e) {
          if (generation !== this.generation) return;
          logWarn(["frontend"], "the delivery source could not be read again", {
            reason: e instanceof Error ? e.name : typeof e,
          });
        }
      } while (this.resolveAgain && generation === this.generation);
    };
    const pending = run().finally(() => {
      if (this.resolving === pending) this.resolving = null;
    });
    this.resolving = pending;
    return pending;
  };

  /**
   * MDL-FR-JIKK / NAW-FR-PHGO / SDL-FR-MCGI: show the Delivery
   * lens, with an item to select, reveal, and centre, or with none for null.
   */
  showDeliveryItem = (itemId: string | null): void => {
    this.set({
      lens: "delivery",
      ...(itemId !== null ? { deliveryReveal: { itemId, nonce: ++this.nonce } } : {}),
    });
  };

  consumeDeliveryReveal = (nonce: number): void => {
    if (this.state.deliveryReveal?.nonce === nonce) this.set({ deliveryReveal: null });
  };

  /** SDL-FR-CFHH: ask the Delivery lens to add a task, and show that lens. */
  requestPlanWork = (name: string, references: readonly string[]): void => {
    this.set({ lens: "delivery", planWork: { name, references: [...references], nonce: ++this.nonce } });
  };

  consumePlanWork = (nonce: number): void => {
    if (this.state.planWork?.nonce === nonce) this.set({ planWork: null });
  };

  /** WQU-FR-HFMJ: ask the Delivery lens to add an item of `kind` under `parentId`, and show that lens. */
  requestPlanAdd = (parentId: string | null, kind: "feature" | "task" | "defect"): void => {
    this.set({ lens: "delivery", planAdd: { parentId, kind, nonce: ++this.nonce } });
  };

  consumePlanAdd = (nonce: number): void => {
    if (this.state.planAdd?.nonce === nonce) this.set({ planAdd: null });
  };

  /** SDL-FR-VUQH: turning **unplanned** on turns **gaps only** off. */
  toggleUnplanned = (): void => {
    const on = !this.state.unplanned;
    this.set({ unplanned: on, ...(on ? { gapsOnly: false } : {}) });
  };

  subscribeDeliveryDirty = (listener: () => void): (() => void) => {
    this.dirtyListeners.add(listener);
    return () => {
      this.dirtyListeners.delete(listener);
    };
  };

  /** SMP-FR-SWUL: whether the Map tab shows its dirty indicator. */
  deliveryDirty = (): boolean => this.deliveryDirtyFlag;

  /** SMP-FR-SWUL: the Delivery lens sets this while it holds unsaved Flow changes. */
  setDeliveryDirty = (dirty: boolean): void => {
    if (this.deliveryDirtyFlag === dirty) return;
    this.deliveryDirtyFlag = dirty;
    for (const listener of [...this.dirtyListeners]) listener();
  };

  /**
   * SMP-FR-SWUL: the Delivery lens registers the write of its unsaved Flow
   * changes (FLO-FR-27), and null when it holds none. File → Save calls
   * `saveDelivery` while the Map tab is the active tab.
   */
  setDeliverySave = (handler: (() => Promise<void>) | null): void => {
    this.deliverySaveHandler = handler;
  };

  /** SMP-FR-SWUL: write the unsaved changes of the Delivery lens, if any. */
  saveDelivery = async (): Promise<void> => {
    if (!this.deliveryDirtyFlag || !this.deliverySaveHandler) return;
    await this.deliverySaveHandler();
  };

  /**
   * SMP-FR-PMCX: load the index once; a session that holds one loads nothing.
   * An answer with no index is read again, because the author can turn OpenSpec
   * on meanwhile. The view stays until the new answer is there.
   * SMP-FR-RNLH / SMP-FR-ONSD: a failed load stays failed, through a lens
   * switch or a remount, until Retry (`retry`).
   */
  load = async (): Promise<void> => {
    const again = this.state.status === "ready" && this.state.index?.source === "none";
    if ((this.state.status !== "idle" && !again) || this.loadingAgain) return;
    const generation = this.generation;
    if (again) this.loadingAgain = true;
    else this.set({ status: "loading" });
    try {
      const index = await this.ops.load().finally(() => (this.loadingAgain = false));
      if (generation !== this.generation) return;
      if (again && index.source === "none") return;
      this.set({ status: "ready", errorCode: null, errorFailure: null, index });
      const tree = this.tree()!;
      // SMI-FR-WDAB: a selection the new index holds no node of clears.
      const selected = this.state.selection;
      if (selected && !refExists(tree, selected)) this.set({ selection: null });
      logInfo(["frontend"], "specification map loaded", {
        source: index.source ?? "unnamed",
        roots: index.roots.length,
        specs: tree.specs.size,
        changes: tree.changes.size,
        dependencies: index.dependencies.length,
      });
      const pending = this.state.pendingPath;
      if (pending !== null) {
        this.set({ pendingPath: null });
        this.selectByPath(pending);
      }
    } catch (e) {
      if (generation !== this.generation) return;
      // SMP-FR-ONSD / SMP-FR-KBXW: the error state names a code it routes on,
      // and the log holds the code alone.
      const failure = toOpenSpecFailure(e);
      const code = failure.code;
      logError(["frontend"], "specification map could not be loaded", {
        code,
        cause: failure.cause ?? "",
      });
      this.set({
        status: "error",
        errorCode: code,
        errorFailure: hasNotice(failure) ? failure : null,
      });
    }
  };

  /** SMP-FR-ONSD: the Retry button. */
  retry = (): Promise<void> => {
    if (this.state.status !== "error") return Promise.resolve();
    this.set({ status: "idle" });
    return this.load();
  };

  select = (ref: MapRef | null): void => {
    this.set({ selection: ref });
  };

  /**
   * SMI-FR-PRSL: select the spec node a project path names, show it at the last
   * level, and centre it. A path no spec node holds changes nothing; a path
   * that arrives before the index loads applies once it loads.
   */
  selectByPath = (path: string): void => {
    const tree = this.tree();
    if (!tree) {
      this.set({ pendingPath: path });
      return;
    }
    if (isOpenSpecIndex(tree.index)) {
      // SMI-FR-QCUC: every requirement of a capability has its spec file as
      // its path, so the file names the capability node.
      const holder = tree.holderByPath.get(path);
      if (!holder) return;
      const ref: MapRef = { kind: "index", id: holder };
      this.set({ selection: ref, zoom: { ref, nonce: ++this.nonce, lastLevel: true } });
      return;
    }
    const code = tree.specByPath.get(path);
    if (!code) return;
    const ref: MapRef = { kind: "spec", code };
    this.set({ selection: ref, zoom: { ref, nonce: ++this.nonce } });
  };

  /** SMI-FR-RPCO: show a node at the level it renders at and centre it. */
  zoomTo = (ref: MapRef): void => {
    this.set({ zoom: { ref, nonce: ++this.nonce } });
  };

  consumeZoom = (nonce: number): void => {
    if (this.state.zoom?.nonce === nonce) this.set({ zoom: null });
  };

  setView = (view: MapView): void => {
    this.set({ view });
  };

  /** SMZ-FR-FOXU / SMZ-FR-LWEQ: focus a subtree, or end the focus with null. */
  setFocus = (focusId: string | null): void => {
    this.set({ focusId, view: INITIAL_VIEW });
  };

  toggleDeps = (): void => {
    this.set({ showDeps: !this.state.showDeps });
  };

  /** SDL-FR-VUQH: turning **gaps only** on turns **unplanned** off. */
  toggleGaps = (): void => {
    const on = !this.state.gapsOnly;
    this.set({ gapsOnly: on, ...(on ? { unplanned: false } : {}) });
  };

  /**
   * SMI-FR-QWOP: open or close the inspector. SMP-FR-JVCU: only a change of the
   * docked inspector is saved; the overlay keeps its default.
   */
  setInspectorOpen = (open: boolean, docked = false): void => {
    this.set({ inspectorOpen: open });
    if (docked) this.saveFields({ inspectorOpen: open });
  };

  private setDiscussion(patch: Partial<MapDiscussionState>): void {
    this.set({ discussion: { ...this.state.discussion, ...patch } });
  }

  /** SMP-FR-WNLR: show or hide the Discussion column. */
  setDiscussionVisible = (visible: boolean): void => {
    if (this.state.discussion.visible === visible) return;
    this.setDiscussion({ visible });
  };

  /** SMP-FR-SWCL: set the split between the canvas side and the column. */
  setDiscussionRatio = (ratio: SplitRatio): void => {
    if (this.state.discussion.ratio === ratio) return;
    logInfo(["frontend"], "map discussion split changed", {
      ratio: typeof ratio === "number" ? "dragged" : ratio,
    });
    this.setDiscussion({ ratio });
  };

  /** SMP-FR-SWCL: the accelerator moves to the next preset. */
  cycleDiscussionRatio = (): void => {
    this.setDiscussionRatio(cycleRatio(this.state.discussion.ratio));
  };

  /** SMP-FR-EIUP: read one thread of the column. */
  selectDiscussionThread = (threadId: string): void => {
    const held = this.state.discussion;
    if (held.threadId === threadId && !held.composing && held.node === null) return;
    this.setDiscussion({ threadId, composing: false, node: null });
  };

  /**
   * SMP-FR-KHKC: show the opening composer of a new thread, about `node` or,
   * for null, about the whole map.
   */
  composeDiscussion = (node: MapNodeRef | null): void => {
    this.setDiscussion({ composing: true, node });
  };

  /** The author discarded the opening composer of a new thread. */
  cancelDiscussionComposer = (): void => {
    const held = this.state.discussion;
    if (!held.composing && held.node === null) return;
    this.setDiscussion({ composing: false, node: null });
  };

  /**
   * SMP-FR-XASD: the **Whole map** control. Show the open whole-map thread with
   * the latest `updated_at`. Where none is open, show the focused opening
   * composer of a whole-map thread. Returns the id of the thread shown, or null
   * for the composer.
   */
  showWholeMap = (threads: readonly Discussion[]): string | null => {
    const latest = latestWholeMapThread(threads);
    logDebug(["frontend"], "map discussion returns to the whole map", { thread: latest !== null });
    if (latest) {
      this.setDiscussion({ threadId: latest.id, composing: false, node: null });
      return latest.id;
    }
    const held = this.state.discussion;
    this.setDiscussion({ composing: true, node: null, focusSignal: held.focusSignal + 1 });
    return null;
  };

  /**
   * SMP-FR-HZIG: Cancel in the opening composer of a node. Show the thread the
   * column showed before the last Discuss, where that thread is still open.
   * Else act as **Whole map**. Returns the id of the thread shown, or null for
   * the composer.
   */
  cancelNodeComposer = (threads: readonly Discussion[]): string | null => {
    const back = this.state.discussion.returnTo;
    const open = threads.filter((t) => !t.resolved);
    // Where the column showed the first open tab, that tab is the thread to show.
    const id = back ? (back.threadId ?? open[0]?.id ?? null) : null;
    if (id !== null && open.some((t) => t.id === id)) {
      logDebug(["frontend"], "map discussion node composer cancelled", { returned: "thread" });
      this.setDiscussion({ threadId: id, composing: false, node: null });
      return id;
    }
    logDebug(["frontend"], "map discussion node composer cancelled", { returned: "whole map" });
    return this.showWholeMap(threads);
  };

  /** SMP-FR-HSZM / CMT-FR-17: expand or collapse the resolved disclosure. */
  setDiscussionShowResolved = (showResolved: boolean): void => {
    if (this.state.discussion.showResolved === showResolved) return;
    this.setDiscussion({ showResolved });
  };

  /**
   * SMP-FR-IHFM: the **Discuss** entry of a node. The column shows, and asks for
   * the latest open thread of the node (`discussSignal`). Until that answer
   * comes, the column holds the opening composer of the node.
   */
  discuss = (node: MapNodeRef): void => {
    logInfo(["frontend"], "map tab opens a node discussion", { lens: node.lens, kind: node.kind });
    const held = this.state.discussion;
    this.setDiscussion({
      visible: true,
      composing: true,
      node,
      // SMP-FR-HZIG: the thread the column showed before this Discuss. An
      // opening composer is no thread.
      returnTo: held.composing ? null : { threadId: held.threadId },
      focusSignal: held.focusSignal + 1,
      discussSignal: held.discussSignal + 1,
    });
  };

  /** SMP-FR-IHFM: the look-up of the Discuss `signal` answered. */
  noteDiscussLooked = (signal: number): void => {
    if (this.state.discussion.lookedSignal >= signal) return;
    this.setDiscussion({ lookedSignal: signal });
  };

  /** SMP-FR-DUUU: record the node selected on the canvas of the Delivery lens. */
  setDeliveryNode = (node: MapNodeRef | null): void => {
    const held = this.state.deliveryNode;
    if (sameMapNode(held, node) && held?.label === node?.label) return;
    this.set({ deliveryNode: node });
  };

  /**
   * SMP-FR-QHBV: `revealDiscussion` of a Map thread. The column shows and reads
   * the thread. A resolved thread is read with the resolved disclosure expanded.
   */
  revealThread = (threadId: string, resolved: boolean): void => {
    this.setDiscussion({
      visible: true,
      threadId,
      composing: false,
      node: null,
      ...(resolved ? { showResolved: true } : {}),
    });
    this.set({ threadReveal: { threadId, nonce: ++this.nonce } });
  };

  /**
   * SMP-FR-VCEU: the column that holds the Map threads found the revealed
   * thread. A thread about an item of the delivery plan asks the Delivery lens
   * for the issue view of that item. Every other thread stays in the column.
   */
  resolveThreadReveal = (thread: Pick<Discussion, "id" | "mapNode">): void => {
    if (this.state.threadReveal?.threadId !== thread.id) return;
    const node = thread.mapNode;
    if (node?.lens !== "delivery") {
      this.set({
        threadReveal: null,
        ...(this.state.lens === "delivery"
          ? { issueReveal: { itemId: null, threadId: thread.id, nonce: ++this.nonce } }
          : {}),
      });
      return;
    }
    this.set({
      threadReveal: null,
      lens: "delivery",
      issueReveal: { itemId: node.id, threadId: thread.id, nonce: ++this.nonce },
    });
  };

  consumeIssueReveal = (nonce: number): void => {
    if (this.state.issueReveal?.nonce === nonce) this.set({ issueReveal: null });
  };

  /** MIV-FR-THGX / MIV-FR-BYHD: show or hide a side column of the issue view, or set the width. */
  setIssueColumns = (patch: Partial<IssueColumnsState>): void => {
    const held = this.state.issueColumns;
    const next = { ...held, ...patch };
    if (
      next.properties === held.properties &&
      next.discussion === held.discussion &&
      next.discussionWidth === held.discussionWidth
    ) {
      return;
    }
    if (next.properties !== held.properties || next.discussion !== held.discussion) {
      logInfo(["frontend"], "issue view columns changed", {
        properties: next.properties,
        discussion: next.discussion,
      });
    }
    this.set({ issueColumns: next });
  };

  /**
   * SMP-FR-EIUP: select the node of a thread on the canvas of its lens. A node
   * that the index no longer holds changes nothing.
   */
  showMapNode = (node: MapNodeRef): void => {
    if (node.lens === "delivery") {
      this.showDeliveryItem(node.id);
      return;
    }
    const tree = this.tree();
    const ref: MapRef =
      node.kind === "spec" ? { kind: "spec", code: node.id } : { kind: "index", id: node.id };
    if (!tree || !refExists(tree, ref)) return;
    this.set({ lens: "specifications", selection: ref, zoom: { ref, nonce: ++this.nonce } });
  };

  /**
   * SMP-FR-BXAP: closing the tab resets the view of each lens and the focus,
   * and nothing else.
   */
  resetView = (): void => {
    this.set({
      view: INITIAL_VIEW,
      focusId: null,
      zoom: null,
      delivery: { ...this.state.delivery, view: null },
    });
  };

  /** SMP-FR-MEZK: a project or worktree switch discards the whole session. */
  clear = (): void => {
    this.generation += 1;
    this.treeCache = null;
    this.decidingLens = false;
    this.resolving = null;
    this.resolveAgain = false;
    this.deliverySaveHandler = null;
    this.viewProject = null;
    this.savedRead = null;
    this.touched.clear();
    this.unsavedFields = {};
    this.state = initialState();
    this.version += 1;
    for (const listener of [...this.listeners]) listener();
    this.setDeliveryDirty(false);
  };
}
