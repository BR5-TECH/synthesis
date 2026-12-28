/**
 * TAB-FR-WQPN / TAB-FR-HRVA: the saved form of a project's tab strip.
 *
 * The backend stores each tab as an id, a kind, a label, a pin, the scroll
 * offsets, and one JSON string (`data`) that only this module reads
 * (GSS-FR-WKST). This module turns the live strip into that record and back,
 * and it checks the shape of each saved tab: a tab it cannot read is not
 * restored. Whether the target of a tab still exists is checked elsewhere
 * (`workspaceRestore.ts`, TAB-FR-MDKC).
 */
import type { PersistedTab, Tab, WorkspaceState } from "../types";
import { DASHBOARD_TAB, SPEC_MAP_TAB } from "../hooks/shell/tabRecords";
import { seedTabScroll, tabScrollSnapshot } from "./tabScroll";

/** The shape of the record this build writes. */
export const WORKSPACE_VERSION = 1;

/** The fields of a tab that the record carries outside `data`. */
const OUTSIDE_DATA = new Set(["id", "label", "kind", "dirty"]);

/** TAB-FR-WQPN: a draft preview tab is never saved. */
function isSaved(tab: Tab): boolean {
  return tab.kind !== "draftPreview";
}

/**
 * A scroll surface can hold a NUL separator (`documentSurface`). The record
 * goes into TOML, so the key is encoded and a NUL never reaches the file.
 */
const encodeSurface = (surface: string) => encodeURIComponent(surface);
function decodeSurface(key: string): string | null {
  try {
    return decodeURIComponent(key);
  } catch {
    return null;
  }
}

/** TAB-FR-WQPN: the record of the strip as it stands now. */
export function serializeStrip(
  tabs: readonly Tab[],
  activeTab: string,
  pinned: ReadonlySet<string>,
): WorkspaceState {
  const saved = tabs.filter(isSaved).map((tab): PersistedTab => {
    const data: Record<string, unknown> = {};
    for (const [key, value] of Object.entries(tab)) {
      if (!OUTSIDE_DATA.has(key) && value !== undefined) data[key] = value;
    }
    const scroll: Record<string, number> = {};
    for (const [surface, top] of Object.entries(tabScrollSnapshot(tab.id))) {
      if (Number.isFinite(top) && top > 0) scroll[encodeSurface(surface)] = top;
    }
    return {
      id: tab.id,
      kind: tab.kind ?? "",
      label: tab.label,
      pinned: pinned.has(tab.id),
      data: JSON.stringify(data),
      scroll,
    };
  });
  return { version: WORKSPACE_VERSION, activeTab, tabs: saved };
}

const isString = (v: unknown): v is string => typeof v === "string" && v.length > 0;
const isRecord = (v: unknown): v is Record<string, unknown> =>
  typeof v === "object" && v !== null && !Array.isArray(v);

/**
 * Whether a parsed tab holds the fields its kind needs to render. A tab that
 * fails here would render on nothing, so it is not restored.
 */
function hasItsFields(tab: Tab): boolean {
  switch (tab.kind) {
    case undefined:
      return tab.id === DASHBOARD_TAB.id || isString(tab.artifactId);
    case "editor":
    case "flow":
      return isString(tab.artifactId);
    case "diff":
      return isRecord(tab.diff) && isString(tab.diff.path) && isRecord(tab.diff.scope);
    case "search":
      return isRecord(tab.search) && typeof tab.search.query === "string";
    case "draft":
      return isString(tab.draftId);
    case "conversation":
      return isString(tab.threadId) || isString(tab.noteId) || isRecord(tab.ownerTarget);
    case "document":
    case "pdf":
      return isString(tab.documentId);
    case "openspecChange":
      return (
        isRecord(tab.openspecChange) &&
        isRecord(tab.openspecChange.location) &&
        isString(tab.openspecChange.name)
      );
    case "terminal":
      return isString(tab.terminalId);
    case "map":
      return tab.id === SPEC_MAP_TAB.id;
    // TAB-FR-RHHY: a Factory tab names its subject.
    case "factory":
      return isRecord(tab.factory) && isString(tab.factory.kind);
    case "history":
      return isRecord(tab.history) && isString(tab.history.entityId) && isString(tab.history.hash);
    default:
      return false;
  }
}

/** One saved tab read back, with what else the strip keeps of it. */
export interface ParsedTab {
  tab: Tab;
  pinned: boolean;
  scroll: Record<string, number>;
}

/** A saved tab, read back, or null when it cannot be read. */
export function parseTab(saved: PersistedTab): ParsedTab | null {
  if (!isString(saved?.id) || typeof saved.label !== "string") return null;
  if (saved.kind === "draftPreview") return null;
  let data: unknown;
  try {
    data = JSON.parse(saved.data || "{}");
  } catch {
    return null;
  }
  if (!isRecord(data)) return null;
  const tab = { ...data, id: saved.id, label: saved.label } as Tab;
  if (saved.kind) tab.kind = saved.kind as Tab["kind"];
  if (tab.id === DASHBOARD_TAB.id) {
    return { tab: DASHBOARD_TAB, pinned: saved.pinned === true, scroll: {} };
  }
  if (!hasItsFields(tab)) return null;
  const scroll: Record<string, number> = {};
  if (isRecord(saved.scroll)) {
    for (const [key, top] of Object.entries(saved.scroll)) {
      const surface = decodeSurface(key);
      if (surface !== null && typeof top === "number" && Number.isFinite(top)) {
        scroll[surface] = top;
      }
    }
  }
  return { tab, pinned: saved.pinned === true, scroll };
}

/**
 * Every saved tab that can be read, in strip order, each id once. A record
 * that is not a strip at all gives an empty list.
 */
export function parseStrip(state: WorkspaceState | null | undefined): ParsedTab[] {
  if (!state || !Array.isArray(state.tabs)) return [];
  const seen = new Set<string>();
  const out: ParsedTab[] = [];
  for (const saved of state.tabs) {
    const parsed = parseTab(saved);
    if (!parsed || seen.has(parsed.tab.id)) continue;
    seen.add(parsed.tab.id);
    out.push(parsed);
  }
  return out;
}

/** TAB-FR-HRVA: give each restored tab the scroll offsets it was saved with. */
export function seedRestoredScroll(restored: readonly ParsedTab[]): void {
  for (const { tab, scroll } of restored) seedTabScroll(tab.id, scroll);
}
