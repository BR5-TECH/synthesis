/**
 * The tabs of the edit redirect (`EDR-edit-redirect.md` EDR-FR-PUCS,
 * EDR-FR-RAFI, EDR-FR-XKWB, EDR-FR-HVLA, EDR-FR-SIZE; `TAB-tabs.md`
 * TAB-FR-ADMN, TAB-FR-IUSZ).
 *
 * A stream choice moves an Editor tab to the file of the stream: the tab gets
 * the document key of the stream (`state/streamDocKey.ts`), so the same file
 * of the branch and of the stream are two tabs, and the editor loads the file
 * from the working copy of the stream. A choice to write the branch moves the
 * tab back. The stream of a tab that the project no longer lists is marked in
 * the label of the tab.
 */
import { useEffect, useRef, useSyncExternalStore, type Dispatch, type SetStateAction } from "react";

import { logInfo, logWarn } from "../../logging";
import { startEditRedirectSession } from "../../state/editRedirect";
import type { EditSessionStore } from "../../state/editSessions";
import {
  editRedirectSnapshot,
  noteStreamsOfTabs,
  requestEditorFocus,
  subscribeEditRedirect,
} from "../../state/editRedirect";
import { setRedirectApplier } from "../../state/mainBranchWrite";
import {
  parseStreamDocKey,
  pathOfDocKey,
  redirectedLabel,
  redirectedTooltip,
  removedStreamLabel,
  streamDocKey,
} from "../../state/streamDocKey";
import { setStreamFileOpener } from "../../state/streamFiles";
import { resolveTabType } from "./tabType";
import { showToast } from "../../state/toasts";
import type { EditRedirect, Tab } from "../../types";

export interface EditRedirectTabsDeps {
  tabs: Tab[];
  setTabs: Dispatch<SetStateAction<Tab[]>>;
  activateTab: (id: string) => void;
  setPinnedTabs: Dispatch<SetStateAction<ReadonlySet<string>>>;
  sessions: EditSessionStore;
  /** Whether the project window shows the IDE. */
  active?: boolean;
  projectPath?: string | null;
}

const isEditorTab = (t: Tab) => (t.kind === undefined || t.kind === "editor") && !!t.artifactId;
const tabIdOf = (key: string) => `art:${key}`;
const baseName = (path: string) => path.split("/").pop() ?? path;

/** The fields of the tab for a document key and the redirect that holds it. */
export function redirectedTab(tab: Tab, path: string, redirect: EditRedirect, branch: string | null): Tab {
  const { streamId: _s, streamName: _n, streamGone: _g, tooltip: _t, ...rest } = tab;
  const fileName = baseName(path);
  if (redirect.kind !== "stream") {
    return { ...rest, id: tabIdOf(path), label: fileName, artifactId: path };
  }
  return {
    ...rest,
    id: tabIdOf(streamDocKey(redirect.streamId, path)),
    label: redirectedLabel(fileName, redirect.streamName),
    tooltip: redirectedTooltip(fileName, redirect.streamName, branch),
    artifactId: streamDocKey(redirect.streamId, path),
    streamId: redirect.streamId,
    streamName: redirect.streamName,
  };
}

export function useEditRedirectTabs(deps: EditRedirectTabsDeps): void {
  const live = useRef(deps);
  live.current = deps;

  // EDR-FR-JZVG / EDR-FR-SIZE: follow the edit redirect of the open project.
  useEffect(() => {
    if (!deps.active) return;
    return startEditRedirectSession();
  }, [deps.active, deps.projectPath]);

  useEffect(() => {
    setRedirectApplier((redirect, key, branch) => {
      void (async () => {
        const { tabs, setTabs, activateTab, setPinnedTabs, sessions } = live.current;
        const old = tabs.find((t) => isEditorTab(t) && t.artifactId === key);
        if (!old) return;
        const path = pathOfDocKey(key);
        const next = redirectedTab(old, path, redirect, branch);
        const nextKey = next.artifactId as string;
        if (nextKey === key) return;
        // The edits of the tab so far go where they went; then the tab moves.
        const flushed = await sessions.flush(key);
        if (!flushed.ok) {
          logWarn(["frontend"], "edit redirect kept the tab: its edits are not saved", {});
          showToast({
            key: "edit-redirect-moved",
            level: "Error",
            title: "The edits did not move",
            body: "The file has edits that could not be saved. Save them, then choose again.",
            address: null,
          });
          return;
        }
        sessions.closeTab(key);
        sessions.openTab(nextKey);
        requestEditorFocus(nextKey);
        const existing = live.current.tabs.some((t) => t.id === next.id);
        setTabs((ts) => {
          const without = ts.filter((t) => t.id !== old.id);
          if (existing) return without;
          return ts.map((t) => (t.id === old.id ? next : t));
        });
        setPinnedTabs((pinned) => {
          if (!pinned.has(old.id)) return pinned;
          const moved = new Set(pinned);
          moved.delete(old.id);
          moved.add(next.id);
          return moved;
        });
        activateTab(next.id);
        logInfo(["frontend"], "tab moved by the edit redirect", {
          to: redirect.kind,
          streamId: redirect.kind === "stream" ? redirect.streamId : "",
        });
        if (redirect.kind === "stream") {
          showToast({
            key: "edit-redirect-moved",
            level: "Info",
            title: `Edits go to the stream ${redirect.streamName}`,
            body: "The file is open from the stream. The branch stays as it is.",
            address: null,
          });
        }
      })();
    });
    return () => setRedirectApplier(null);
  }, []);

  // PCR-FR-ZSVJ, EDR-FR-HVLA: the file of a stream that holds an accepted edit.
  useEffect(() => {
    setStreamFileOpener(({ path, streamId, name, branch }) => {
      const { tabs, setTabs, activateTab, sessions } = live.current;
      const redirect: EditRedirect = { kind: "stream", streamId, streamName: name, streamBranch: branch };
      const known = tabs.find((t) => isEditorTab(t) && t.artifactId === path);
      const base: Tab = known ?? { id: tabIdOf(path), label: baseName(path), kind: "editor", artifactId: path };
      const next = redirectedTab(base, path, redirect, null);
      if (!tabs.some((t) => t.id === next.id)) {
        setTabs((ts) => [...ts, next]);
        if (next.type === undefined) resolveTabType(setTabs, next.id, path);
      }
      sessions.openTab(next.artifactId as string);
      activateTab(next.id);
      logInfo(["frontend"], "file of a stream opened", { streamId });
    });
    return () => setStreamFileOpener(null);
  }, []);

  // EDR-FR-SIZE: the tabs name their streams, and the store checks them.
  const streamIds = deps.tabs
    .map((t) => t.streamId)
    .filter((id): id is string => typeof id === "string");
  const named = [...new Set(streamIds)].sort();
  useEffect(() => {
    noteStreamsOfTabs(named);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [named.join("\u0000")]);

  const removed = useSyncExternalStore(subscribeEditRedirect, () => editRedirectSnapshot().removed);
  useEffect(() => {
    const { tabs, setTabs } = live.current;
    const stale = tabs.filter((t) => t.streamId && removed.has(t.streamId) && !t.streamGone);
    if (stale.length === 0) return;
    setTabs((ts) =>
      ts.map((t) => {
        if (!t.streamId || !removed.has(t.streamId) || t.streamGone) return t;
        const path = parseStreamDocKey(t.artifactId ?? "")?.path ?? "";
        const name = t.streamName ?? "";
        return {
          ...t,
          streamGone: true,
          label: removedStreamLabel(baseName(path), name),
          tooltip: `${baseName(path)}: the stream ${name} is removed. Nothing is written from this tab.`,
        };
      }),
    );
  }, [removed, deps.tabs]);
}
