/**
 * The view of the Dashboard that is restored per project: the cut of the
 * conversation (`DSH-dashboard.md` DSH-FR-LQRT), the side with what it shows
 * and its width (`DSD-dashboard-side.md` DSD-FR-PXZR, DSD-FR-ZBAK), the
 * component filter (`PRL-project-line.md` PRL-FR-TVLZ), and the view of the
 * work queue (`WQU-work-queue.md` WQU-FR-PBWO, WQU-FR-ZVNH).
 *
 * The values live in the per-project layout record (`factoryView`). A change
 * writes nothing to the plan, to the Factory state, or to the conversation.
 * The store is outside React, because the Dashboard goes when the author
 * opens another tab, and it must come back as it was.
 */
import { useCallback, useEffect, useSyncExternalStore } from "react";

import { logWarn } from "../logging";
import type { FactoryViewPreferences } from "../types";
import { loadLayoutPreferences, patchLayoutPreferences } from "./layoutPreferences";

/** DSD-FR-CBFB: the one thing that the side shows. */
export type SideThing =
  | { kind: "document"; path: string; hunkId?: string }
  | { kind: "feature"; itemId: string }
  | { kind: "change_request"; itemId: string }
  | { kind: "run"; runId: string; view: "question" | "failure" | "cost_gate" | "run" }
  | { kind: "merge"; itemId: string }
  | { kind: "milestone"; itemId: string }
  /** DPR-FR-VDGK: a plan proposal of the conversation, at one of its parts. */
  | { kind: "proposal"; discussionId: string; proposalId: string; rowKey?: string }
  /** DPR-FR-OZTN: a follow-up that a run proposed. */
  | { kind: "follow_up"; runId: string; followUpId: string }
  | { kind: "waits" }
  /** IMQ: the implementation queue. */
  | { kind: "queue" }
  /** AFT: all features. */
  | { kind: "features" }
  | { kind: "conflicts" }
  /** DRV-FR-EFCV: the differences of one drift check. */
  | { kind: "drift"; checkId: string };

/** WQU-FR-PBWO. */
export type QueueView = "who" | "order";

export interface DashboardView {
  /** The stored view of the project was read. */
  ready: boolean;
  /** DSH-FR-HELS: messages up to this instant are hidden, or null with no cut. */
  cutAt: string | null;
  /** DSH-FR-LKHX: the author saw the messages up to this instant, or null before the first visit. */
  conversationReadAt: string | null;
  /** PRL-FR-YHJH: the selected component, or null for Program. */
  component: string | null;
  queueView: QueueView;
  /** WQU-FR-ZVNH. */
  showDelivered: boolean;
  /** DSD-FR-FQJN: what the side shows, or null while it is closed. */
  side: SideThing | null;
  /** DSD-FR-FQJN: the things that **Back** returns to, the nearest last. In memory alone. */
  back: SideThing[];
  /** The part of the width that the side takes, 0 to 1. */
  sideShare: number;
}

export const DEFAULT_SIDE_SHARE = 0.4;
export const MIN_SIDE_SHARE = 0.28;
export const MAX_SIDE_SHARE = 0.62;

const EMPTY: DashboardView = {
  ready: false,
  cutAt: null,
  conversationReadAt: null,
  component: null,
  queueView: "who",
  showDelivered: false,
  side: null,
  back: [],
  sideShare: DEFAULT_SIDE_SHARE,
};

const views = new Map<string, DashboardView>();
/** The fields that the author changed before the stored view arrived. They win over it. */
const touched = new Map<string, Set<keyof DashboardView>>();
const loading = new Set<string>();
const listeners = new Set<() => void>();
const NO_PROJECT = "";

export function resetDashboardViewForTest(): void {
  views.clear();
  touched.clear();
  loading.clear();
  listeners.clear();
  shown = NO_PROJECT;
  early.clear();
}

const text = (value: unknown): string | null => (typeof value === "string" && value !== "" ? value : null);

/** The stored side, or null where the record holds none that this build knows. */
export function readSide(value: unknown): SideThing | null {
  if (!value || typeof value !== "object") return null;
  const saved = value as Record<string, unknown>;
  const id = text(saved.id);
  switch (saved.kind) {
    case "waits":
      return { kind: "waits" };
    case "queue":
      return { kind: "queue" };
    case "features":
      return { kind: "features" };
    case "conflicts":
      return { kind: "conflicts" };
    case "document":
      return id ? { kind: "document", path: id } : null;
    case "drift":
      return id ? { kind: "drift", checkId: id } : null;
    case "run":
      return id ? { kind: "run", runId: id, view: "run" } : null;
    case "proposal":
    case "follow_up": {
      const at = id?.lastIndexOf(" ") ?? -1;
      if (!id || at < 1) return null;
      const [owner, own] = [id.slice(0, at), id.slice(at + 1)];
      return saved.kind === "proposal"
        ? { kind: "proposal", discussionId: owner, proposalId: own }
        : { kind: "follow_up", runId: owner, followUpId: own };
    }
    case "feature":
    case "change_request":
    case "merge":
    case "milestone":
      return id ? { kind: saved.kind, itemId: id } : null;
    default:
      return null;
  }
}

/** The id of the subject of a side. A thing of two ids holds both, with a space between them. */
function idOf(side: SideThing): string | null {
  switch (side.kind) {
    case "document":
      return side.path;
    case "run":
      return side.runId;
    case "drift":
      return side.checkId;
    case "proposal":
      return `${side.discussionId} ${side.proposalId}`;
    case "follow_up":
      return `${side.runId} ${side.followUpId}`;
    case "waits":
    case "queue":
    case "features":
    case "conflicts":
      return null;
    default:
      return side.itemId;
  }
}

/** The stored form of a side: its kind and the id of its subject. */
export function savedSide(side: SideThing | null): { kind: string; id: string | null } | null {
  if (!side) return null;
  return { kind: side.kind, id: idOf(side) };
}

/** Whether two things are the same subject. The hunk and the view of a run are places in it. */
export function sameThing(a: SideThing | null, b: SideThing | null): boolean {
  const left = savedSide(a);
  const right = savedSide(b);
  return left?.kind === right?.kind && left?.id === right?.id;
}

const share = (value: unknown): number =>
  typeof value === "number" && Number.isFinite(value)
    ? Math.min(MAX_SIDE_SHARE, Math.max(MIN_SIDE_SHARE, value))
    : DEFAULT_SIDE_SHARE;

/** The view of a stored record. A value that this build does not know reads as unset. */
export function readDashboardView(saved: FactoryViewPreferences | null | undefined): DashboardView {
  return {
    ...EMPTY,
    ready: true,
    cutAt: text(saved?.conversationCut),
    conversationReadAt: text(saved?.conversationRead),
    component: text(saved?.component),
    queueView: saved?.queueView === "order" ? "order" : "who",
    showDelivered: saved?.showDeliveredOutside === true,
    side: readSide(saved?.side),
    sideShare: share(saved?.sideShare),
  };
}

function publish(project: string, next: DashboardView): void {
  views.set(project, next);
  listeners.forEach((listener) => listener());
}

/** The project whose view was asked for last: the one of this window. */
let shown = NO_PROJECT;

/** What was seen before the stored view arrived. */
const early = new Map<string, string>();

/** DSH-FR-LKHX: the author saw the messages up to `at`. It never goes back. */
export function noteConversationRead(at: string): void {
  const held = views.get(shown);
  if (!held?.ready) {
    // The conversation can be read before the stored view.
    early.set(shown, at);
    return;
  }
  if (held.conversationReadAt !== null && held.conversationReadAt >= at) return;
  change(shown, { conversationReadAt: at }, { conversationRead: at });
}

function load(project: string): void {
  shown = project;
  if (project === NO_PROJECT || loading.has(project) || views.get(project)?.ready) return;
  loading.add(project);
  void loadLayoutPreferences(project)
    .then((prefs) => readDashboardView(prefs.factoryView))
    .catch(() => readDashboardView(null))
    .then((stored) => {
      if (!loading.delete(project)) return;
      const held = views.get(project) ?? EMPTY;
      const own = Object.fromEntries([...(touched.get(project) ?? [])].map((key) => [key, held[key]]));
      publish(project, { ...stored, ...own, ready: true });
      const seen = early.get(project);
      early.delete(project);
      if (seen !== undefined && project === shown) noteConversationRead(seen);
    });
}

function save(project: string, patch: Partial<FactoryViewPreferences>): void {
  if (project === NO_PROJECT) return;
  void patchLayoutPreferences(project, (base) => ({
    factoryView: { ...(base.factoryView ?? {}), ...patch },
  })).catch((error: unknown) => {
    logWarn(["frontend"], "the Dashboard view could not be saved", { error: String(error) });
  });
}

function change(project: string, patch: Partial<DashboardView>, stored: Partial<FactoryViewPreferences> | null): void {
  const fields = touched.get(project) ?? new Set<keyof DashboardView>();
  (Object.keys(patch) as (keyof DashboardView)[]).forEach((key) => fields.add(key));
  touched.set(project, fields);
  publish(project, { ...(views.get(project) ?? EMPTY), ...patch });
  if (stored) save(project, stored);
}

export interface DashboardViewControls extends DashboardView {
  setCut: (at: string | null) => void;
  selectComponent: (name: string | null) => void;
  setQueueView: (view: QueueView) => void;
  setShowDelivered: (on: boolean) => void;
  /** DSD-FR-FQJN: show `thing` in place of the one that shows. */
  openSide: (thing: SideThing) => void;
  closeSide: () => void;
  goBack: () => void;
  setSideShare: (value: number) => void;
}

/** The view of one project, with its setters. With no key the view lives in memory alone. */
export function useDashboardView(projectKey: string | undefined): DashboardViewControls {
  const project = projectKey ?? NO_PROJECT;
  const view = useSyncExternalStore(
    useCallback((listener: () => void) => {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    }, []),
    () => views.get(project) ?? EMPTY,
  );
  useEffect(() => load(project), [project]);

  const setCut = useCallback((cutAt: string | null) => change(project, { cutAt }, { conversationCut: cutAt }), [project]);
  const selectComponent = useCallback((component: string | null) => change(project, { component }, { component }), [project]);
  const setQueueView = useCallback((queueView: QueueView) => change(project, { queueView }, { queueView }), [project]);
  const setShowDelivered = useCallback(
    (on: boolean) => change(project, { showDelivered: on }, { showDeliveredOutside: on }),
    [project],
  );
  const openSide = useCallback(
    (thing: SideThing) => {
      const held = views.get(project) ?? EMPTY;
      const back = held.side && !sameThing(held.side, thing) ? [...held.back, held.side].slice(-20) : held.back;
      change(project, { side: thing, back }, { side: savedSide(thing) });
    },
    [project],
  );
  const closeSide = useCallback(() => change(project, { side: null, back: [] }, { side: null }), [project]);
  const goBack = useCallback(() => {
    const held = views.get(project) ?? EMPTY;
    const thing = held.back[held.back.length - 1];
    if (thing) change(project, { side: thing, back: held.back.slice(0, -1) }, { side: savedSide(thing) });
  }, [project]);
  const setSideShare = useCallback(
    (value: number) => change(project, { sideShare: share(value) }, { sideShare: share(value) }),
    [project],
  );

  return { ...view, setCut, selectComponent, setQueueView, setShowDelivered, openSide, closeSide, goBack, setSideShare };
}
