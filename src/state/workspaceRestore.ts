/**
 * TAB-FR-HRVA / TAB-FR-MDKC / TAB-FR-BYTE / TAB-FR-NZEF: read the saved strip
 * of the open project and keep the tabs whose target still exists.
 *
 * Each kind of target is checked with one call for all its tabs. A check that
 * fails keeps the tabs it could not check: a target that could not be read is
 * not a target that is gone.
 */
import * as api from "../api";
import { logDebug, logInfo, logWarn } from "../logging";
import type { Tab } from "../types";
import { parseStrip, type ParsedTab } from "./workspaceSnapshot";
import { factoryGone } from "./factoryRestore";
import { pathOfDocKey } from "./streamDocKey";

/** What the strip restores, or null when nothing comes back. */
export interface RestoredStrip {
  tabs: ParsedTab[];
  /** TAB-FR-BYTE: the saved active tab, or the last restored tab. */
  activeTab: string;
}

type Check = (tabs: Tab[]) => Promise<Set<string> | null>;

const editorPath = (tab: Tab): string | null =>
  (tab.kind === undefined || tab.kind === "editor" || tab.kind === "flow") &&
  tab.artifactId
    ? // TAB-FR-IUSZ: a tab of a stream is checked by its path, and a stream
      // that is gone does not drop the tab (EDR-FR-SIZE).
      pathOfDocKey(tab.artifactId)
    : null;

/** Each check answers the ids of the tabs whose target is gone. */
const checks = {
  path: async (tabs) => {
    const paths = tabs.map((t) => editorPath(t) as string);
    const exists = await api.checkPathsExist(paths);
    return new Set(tabs.filter((_, i) => exists[i] === false).map((t) => t.id));
  },
  task: async (tabs) => {
    const listed = new Set((await api.listTasks()).tasks.map((d) => d.id));
    return new Set(tabs.filter((t) => !listed.has(t.draftId ?? "")).map((t) => t.id));
  },
  document: async (tabs) => {
    const listed = new Set((await api.listDocuments()).documents.map((d) => d.id));
    return new Set(tabs.filter((t) => !listed.has(t.documentId ?? "")).map((t) => t.id));
  },
  stream: async (tabs) => {
    const listed = new Set((await api.listWorkStreams()).map((s) => s.stream.id));
    return new Set(
      tabs
        .filter((t) => {
          const location = t.openspecChange?.location;
          return location?.kind === "stream" && !listed.has(location.streamId);
        })
        .map((t) => t.id),
    );
  },
  terminal: async (tabs) => {
    const listed = new Set((await api.listTerminals()).map((s) => s.id));
    return new Set(tabs.filter((t) => !listed.has(t.terminalId ?? "")).map((t) => t.id));
  },
  // TAB-FR-LQME: a Factory tab whose subject no longer exists is dropped.
  factory: factoryGone,
  note: async (tabs) => {
    const listed = new Set((await api.listAllNotes()).map((n) => n.note.id));
    return new Set(tabs.filter((t) => !listed.has(t.noteId ?? "")).map((t) => t.id));
  },
} satisfies Record<string, Check>;

/** Which check a tab needs, or null for a tab that always comes back. */
function checkOf(tab: Tab): keyof typeof checks | null {
  if (editorPath(tab)) return "path";
  switch (tab.kind) {
    case "draft":
      return "task";
    case "document":
    case "pdf":
      return "document";
    case "openspecChange":
      return tab.openspecChange?.location.kind === "stream" ? "stream" : null;
    case "terminal":
      return "terminal";
    case "conversation":
      return tab.noteId ? "note" : null;
    case "factory":
      return tab.factory?.kind === "reconcile" || tab.factory?.kind === "conflicts" ? null : "factory";
    default:
      return null;
  }
}

/** TAB-FR-MDKC: the ids of every tab whose target is gone. */
async function goneTargets(parsed: ParsedTab[]): Promise<Set<string>> {
  const groups = new Map<keyof typeof checks, Tab[]>();
  for (const { tab } of parsed) {
    const check = checkOf(tab);
    if (check) groups.set(check, [...(groups.get(check) ?? []), tab]);
  }
  const gone = new Set<string>();
  await Promise.all(
    [...groups].map(async ([name, tabs]) => {
      try {
        const ids = await checks[name](tabs);
        ids?.forEach((id) => gone.add(id));
      } catch (e) {
        logWarn(["frontend"], "restored tabs kept unchecked", {
          check: name,
          tabs: tabs.length,
          error: e instanceof Error ? e.message : String(e),
        });
      }
    }),
  );
  return gone;
}

/** The saved strip could not be read. It may still be on disk. */
export const STRIP_UNREADABLE = "unreadable";

/**
 * TAB-FR-HRVA: the strip to restore for the open project. Null when nothing
 * is saved or no tab comes back, and `STRIP_UNREADABLE` when the read fails:
 * the strip then stays on the Dashboard (OVW-FR-04).
 */
export async function loadRestorableStrip(): Promise<
  RestoredStrip | null | typeof STRIP_UNREADABLE
> {
  let saved;
  try {
    saved = await api.loadWorkspaceState();
  } catch (e) {
    logWarn(["frontend"], "tab strip read failed", {
      error: e instanceof Error ? e.message : String(e),
      rule: "TAB-FR-HRVA",
    });
    return STRIP_UNREADABLE;
  }
  const parsed = parseStrip(saved);
  const unreadable = (saved?.tabs?.length ?? 0) - parsed.length;
  if (unreadable > 0) {
    logWarn(["frontend"], "saved tabs could not be read", { count: unreadable });
  }
  if (parsed.length === 0) return null;
  const gone = await goneTargets(parsed);
  const kept = parsed.filter(({ tab }) => {
    if (!gone.has(tab.id)) return true;
    // TAB-FR-NZEF: the kind and the rule, never a path or a label.
    logDebug(["frontend"], "restored tab dropped: its target is gone", {
      kind: tab.kind ?? "editor",
      rule: "TAB-FR-MDKC",
    });
    return false;
  });
  if (kept.length === 0) return null;
  const savedActive = saved?.activeTab ?? "";
  const activeTab = kept.some(({ tab }) => tab.id === savedActive)
    ? savedActive
    : kept[kept.length - 1].tab.id;
  logInfo(["frontend"], "tab strip restored", {
    tabs: kept.length,
    dropped: gone.size,
    rule: "TAB-FR-HRVA",
  });
  return { tabs: kept, activeTab };
}
