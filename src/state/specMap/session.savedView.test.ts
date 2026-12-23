/**
 * The saved Map view (`SMP-specification-map.md` SMP-FR-JVCU): a new map
 * session starts from the lens, the toggles, the docked inspector, and the
 * Discussion column saved for the project, and each change of them is saved.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { SpecMapSessionStore } from "./session";
import type { SpecMapOps } from "../../api/specMap";
import type { DeliverySource } from "../../types/delivery";
import type { LayoutPreferences } from "../../types";
import { patchLayoutPreferences, resetLayoutPreferencesCache } from "../layoutPreferences";
import { smallIndex } from "../../test/specMapFixtures";

const logWarn = vi.fn();
vi.mock("../../logging", () => ({
  logDebug: vi.fn(),
  logInfo: vi.fn(),
  logWarn: (...args: unknown[]) => logWarn(...args),
  logError: vi.fn(),
}));

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

const FILE: DeliverySource = { kind: "file", flowId: "flow-1", path: "plan.flow" };
const NONE: DeliverySource = { kind: "none", reason: "no_source" };

/** What `load_layout_preferences` gives back. */
let stored: LayoutPreferences | null;
/** Every record handed to `save_layout_preferences`, in order. */
let saved: LayoutPreferences[];
let saveFails: boolean;
/** Holds the answer of `load_layout_preferences` until the test lets it go. */
let loadGate: Promise<void> | null;

function makeOps(source: DeliverySource = NONE) {
  return {
    load: vi.fn<SpecMapOps["load"]>(async () => smallIndex()),
    getDeliverySource: vi.fn<SpecMapOps["getDeliverySource"]>(async () => source),
  };
}

beforeEach(() => {
  stored = null;
  saved = [];
  saveFails = false;
  loadGate = null;
  logWarn.mockReset();
  invokeMock.mockReset();
  invokeMock.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
    if (cmd === "load_layout_preferences") {
      if (loadGate) await loadGate;
      return stored;
    }
    if (cmd === "save_layout_preferences") {
      if (saveFails) throw new Error("disk full");
      saved.push(args?.preferences as LayoutPreferences);
      return undefined;
    }
    if (cmd === "append_log_records") return undefined;
    return Promise.reject(new Error(`unexpected command ${cmd}`));
  });
  resetLayoutPreferencesCache();
});

afterEach(() => {
  resetLayoutPreferencesCache();
});

/** Wait until every queued patch has run, by queueing one more behind them. */
async function settle(): Promise<LayoutPreferences> {
  return patchLayoutPreferences("/p", { verticalPanelFraction: 0.5 });
}

/** A session that read the saved view of `/p` and chose its lens. */
async function startSession(source: DeliverySource = NONE) {
  const ops = makeOps(source);
  const store = new SpecMapSessionStore(ops);
  const read = store.restoreSavedView("/p");
  await store.decideLens();
  await read;
  return { store, ops };
}

describe("a new map session starts from the saved view (SMP-FR-JVCU)", () => {
  it("SMP-FR-JVCU, SMP-FR-TKUS: a saved lens wins over the default of the delivery source", async () => {
    stored = { mapView: { lens: "specifications" } };
    const { store, ops } = await startSession(FILE);
    expect(store.snapshot().lens).toBe("specifications");
    // The source is still read, for what the lenses show of the plan.
    expect(ops.getDeliverySource).toHaveBeenCalledTimes(1);
    expect(store.snapshot().deliverySource).toEqual(FILE);
  });

  it("SMP-FR-TKUS: with no saved lens the delivery source decides the lens, and the default is not saved", async () => {
    stored = { mapView: { showDeps: false } };
    const { store } = await startSession(FILE);
    expect(store.snapshot().lens).toBe("delivery");
    expect(store.snapshot().showDeps).toBe(false);
    await settle();
    // Only the probe write reaches the record.
    expect(saved).toHaveLength(1);
    expect(saved[0].mapView).toEqual({ showDeps: false });
  });

  it("SMP-FR-JVCU: the dependencies, gaps only, and unplanned toggles start from the saved values", async () => {
    stored = { mapView: { showDeps: false, gapsOnly: true, unplanned: false } };
    const { store } = await startSession();
    expect(store.snapshot()).toMatchObject({ showDeps: false, gapsOnly: true, unplanned: false });
  });

  it("SMP-FR-JVCU, SDL-FR-VUQH: a saved view with gaps only and unplanned both on starts with one of them", async () => {
    stored = { mapView: { gapsOnly: true, unplanned: true } };
    const { store } = await startSession();
    expect(store.snapshot()).toMatchObject({ gapsOnly: true, unplanned: false });
  });

  it("SMP-FR-JVCU, SMP-FR-TKUS: the default lens waits for the saved view, and a saved lens applies first", async () => {
    stored = { mapView: { lens: "specifications" } };
    let open!: () => void;
    loadGate = new Promise<void>((resolve) => (open = resolve));
    const ops = makeOps(FILE);
    const store = new SpecMapSessionStore(ops);
    const read = store.restoreSavedView("/p");
    const deciding = store.decideLens();
    await Promise.resolve();
    expect(ops.getDeliverySource).not.toHaveBeenCalled();
    open();
    await Promise.all([read, deciding]);
    expect(store.snapshot().lens).toBe("specifications");
  });

  it("SMP-FR-JVCU: a lens the author chose while the saved view was read stays, and is saved", async () => {
    stored = { mapView: { lens: "specifications" } };
    let open!: () => void;
    loadGate = new Promise<void>((resolve) => (open = resolve));
    const store = new SpecMapSessionStore(makeOps());
    const read = store.restoreSavedView("/p");
    store.setLens("delivery");
    open();
    await read;
    expect(store.snapshot().lens).toBe("delivery");
    expect((await settle()).mapView?.lens).toBe("delivery");
  });

  it("SMP-FR-WNLR, SMP-FR-JVCU: a saved hidden Discussion column starts hidden; with nothing saved it shows", async () => {
    stored = { mapView: { discussionHidden: true } };
    const hidden = await startSession();
    expect(hidden.store.snapshot().discussion.visible).toBe(false);

    resetLayoutPreferencesCache();
    stored = {};
    const shown = await startSession();
    expect(shown.store.snapshot().discussion.visible).toBe(true);
  });

  it("MIV-FR-QVSU: the issue view starts with the properties and no discussion, or with the saved columns", async () => {
    const fresh = await startSession();
    expect(fresh.store.snapshot().issueColumns).toMatchObject({ properties: true, discussion: false });
    resetLayoutPreferencesCache();
    stored = { mapView: { issuePropertiesHidden: true, issueDiscussionShown: true } };
    const kept = await startSession();
    expect(kept.store.snapshot().issueColumns).toMatchObject({ properties: false, discussion: true });
  });

  it("SMP-FR-JVCU, SMI-FR-QWOP: the saved state of the docked inspector is kept apart from the session's own choice", async () => {
    stored = { mapView: { inspectorOpen: false } };
    const { store } = await startSession();
    expect(store.snapshot().savedInspectorOpen).toBe(false);
    expect(store.snapshot().inspectorOpen).toBeNull();
  });

  it("SMP-FR-JVCU: a saved value this build does not know is ignored", async () => {
    stored = {
      mapView: {
        lens: "timeline",
        showDeps: "no" as unknown as boolean,
        discussionHidden: 1 as unknown as boolean,
      },
    };
    const { store } = await startSession();
    expect(store.snapshot().lens).toBe("specifications");
    expect(store.snapshot().showDeps).toBe(true);
    expect(store.snapshot().discussion.visible).toBe(true);
  });

  it("SMP-FR-JVCU: a toggle changed while the saved view was read keeps the author's value", async () => {
    stored = { mapView: { showDeps: true, gapsOnly: true } };
    let open!: () => void;
    loadGate = new Promise<void>((resolve) => (open = resolve));
    const store = new SpecMapSessionStore(makeOps());
    const read = store.restoreSavedView("/p");
    store.toggleDeps();
    open();
    await read;
    expect(store.snapshot().showDeps).toBe(false);
    expect(store.snapshot().gapsOnly).toBe(true);
    expect((await settle()).mapView).toEqual({ showDeps: false, gapsOnly: true });
  });

  it("SMP-FR-JVCU, SMP-FR-MEZK: a cleared session reads the saved view again, and a read of the old session lands nowhere", async () => {
    stored = { mapView: { showDeps: false } };
    let open!: () => void;
    loadGate = new Promise<void>((resolve) => (open = resolve));
    const store = new SpecMapSessionStore(makeOps());
    const stale = store.restoreSavedView("/p");
    store.clear();
    open();
    await stale;
    expect(store.snapshot().showDeps).toBe(true);

    loadGate = null;
    await store.restoreSavedView("/p");
    expect(store.snapshot().showDeps).toBe(false);
  });
});

describe("a change of the view is saved (SMP-FR-JVCU)", () => {
  it("SMP-FR-JVCU, MIV-FR-QVSU: the lens, the toggles, the Discussion column, and the columns of the issue view merge into the saved view, and other fields stay", async () => {
    stored = { verticalPanelFraction: 0.3, mapView: { inspectorOpen: false } };
    const { store } = await startSession();

    store.setLens("delivery");
    store.toggleDeps();
    store.toggleGaps();
    store.setDiscussionVisible(false);
    store.setIssueColumns({ properties: false, discussion: true });
    store.setIssueColumns({ discussionWidth: 400 });
    const record = await settle();

    expect(record.mapView).toEqual({
      inspectorOpen: false,
      lens: "delivery",
      showDeps: false,
      gapsOnly: true,
      discussionHidden: true,
      issuePropertiesHidden: true,
      issueDiscussionShown: true,
    });
    expect(record.verticalPanelFraction).toBe(0.5);
  });

  it("SMP-FR-JVCU, SDL-FR-VUQH: turning unplanned on also saves gaps only off", async () => {
    stored = { mapView: { gapsOnly: true } };
    const { store } = await startSession();
    store.toggleUnplanned();
    const record = await settle();
    expect(record.mapView).toEqual({ gapsOnly: false, unplanned: true });
  });

  it("SMP-FR-JVCU, SMI-FR-QWOP: a change of the docked inspector is saved, a change of the overlay is not", async () => {
    const { store } = await startSession();
    store.setInspectorOpen(true, false);
    expect((await settle()).mapView).toBeUndefined();

    store.setInspectorOpen(false, true);
    expect((await settle()).mapView).toEqual({ inspectorOpen: false });
  });

  it("SMP-FR-JVCU: the selection, the view, and the focused subtree are not saved", async () => {
    const { store } = await startSession();
    await store.load();
    store.select({ kind: "spec", code: "A1" });
    store.setView({ level: 1, scale: 1, tx: 5, ty: 5, touched: true });
    store.setFocus("g1");
    await settle();
    expect(saved).toHaveLength(1);
    expect(saved[0].mapView).toBeUndefined();
  });

  it("SMP-FR-JVCU: a change made before the project is known is stored once the saved view is read, and wins over it", async () => {
    stored = { mapView: { showDeps: true } };
    const store = new SpecMapSessionStore(makeOps());
    store.toggleDeps();
    await settle();
    expect(saved).toHaveLength(1);
    expect(saved[0].mapView).toEqual({ showDeps: true });

    await store.restoreSavedView("/p");
    expect(store.snapshot().showDeps).toBe(false);
    expect((await settle()).mapView).toEqual({ showDeps: false });
  });

  it("SMP-FR-JVCU: a failed save keeps the change on screen and logs a warning", async () => {
    const { store } = await startSession();
    saveFails = true;
    store.toggleDeps();
    await settle().catch(() => undefined);
    await vi.waitFor(() =>
      expect(logWarn).toHaveBeenCalledWith(["frontend"], "the map view was not stored", expect.anything()),
    );
    expect(store.snapshot().showDeps).toBe(false);
  });
});
