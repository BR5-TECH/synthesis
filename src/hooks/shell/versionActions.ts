/**
 * The two shell routes of the History viewer: open a History detail tab, and
 * restore a version (`HVW-history-viewer.md` HVW-FR-02, HVW-FR-SPVG,
 * HVW-FR-HCRA).
 */
import * as api from "../../api";
import { ERR_UNSAVED_EDIT } from "../../components/History/words";
import { logError, logInfo } from "../../logging";
import type { EditSessionStore } from "../../state/editSessions";
import type { FlowSessionStore } from "../../state/flowSessions";
import { runMainBranchWrite, WRITE_CANCELLED } from "../../state/mainBranchWrite";
import type { HistoryEntity, HistoryVersionTarget, RestoredVersion, Tab } from "../../types";

/**
 * SNV-FR-48 / HVW-FR-01: whether the tab has an artifact with versions: an
 * Editor, a Flow, or a History detail tab. A Diff or Search tab is derived from
 * artifacts without being bound to one.
 */
export const hasHistory = (tab: Tab | undefined): boolean =>
  tab?.kind === "editor" || tab?.kind === "flow" || tab?.kind === "history";

/** HVW-FR-01 / HVW-FR-UKSE: the artifact whose versions the History surface lists. */
export function historyEntityOf(tab: Tab | undefined): HistoryEntity | null {
  if (tab?.history) {
    const { entityId, name, hash } = tab.history;
    return { id: entityId, name, shownHash: hash };
  }
  if (!tab?.artifactId || !hasHistory(tab)) return null;
  return { id: tab.artifactId, name: tab.label, inStream: tab.streamId !== undefined };
}

export interface VersionActionDeps {
  setTabs: (update: (tabs: Tab[]) => Tab[]) => void;
  activateTab: (id: string) => void;
  sessions: EditSessionStore;
  flows: FlowSessionStore;
}

/** HVW-FR-03: the artifact and the version identify the tab. */
export const historyTabId = (target: HistoryVersionTarget) =>
  `history:${target.hash}:${target.entityId}`;

export function createVersionActions({ setTabs, activateTab, sessions, flows }: VersionActionDeps) {
  const openVersion = (target: HistoryVersionTarget) => {
    const id = historyTabId(target);
    const label = `History: ${target.name} @ ${target.shortHash}`;
    setTabs((tabs) =>
      tabs.some((tab) => tab.id === id)
        ? tabs
        : [
            ...tabs,
            {
              id,
              label,
              tooltip: `History: ${target.entityId} @ ${target.shortHash}`,
              kind: "history",
              history: target,
            },
          ],
    );
    activateTab(id);
  };

  /**
   * The file is replaced on disk by an act of the author, so its session is
   * quiesced first and reads the file again after, as a rollback does
   * (EXC-FR-JAWT). Null when the author did not confirm the main branch.
   */
  const restoreVersion = async (target: HistoryVersionTarget): Promise<RestoredVersion | null> => {
    const id = target.entityId;
    // HVW-FR-XOFN: checked before the quiesce, which would hold the pending write.
    if (sessions.get(id)?.dirty || flows.get(id)?.dirty) throw new Error(ERR_UNSAVED_EDIT);
    const held = sessions.has(id);
    if (held) await sessions.quiesce([id]);
    let made: RestoredVersion | typeof WRITE_CANCELLED;
    try {
      made = await runMainBranchWrite("restore_version", () => api.restoreVersion(id, target.hash));
    } catch (e) {
      if (held) sessions.unquiesce(id);
      logError(["frontend"], "version not restored", {
        artifact: id,
        version: target.shortHash,
        reason: String(e).split("\n")[0],
      });
      throw e;
    }
    if (made === WRITE_CANCELLED) {
      if (held) sessions.unquiesce(id);
      return null;
    }
    if (held) await sessions.resetRestored(id);
    if (flows.get(id)) await flows.load(id);
    logInfo(["frontend"], "version restored", {
      artifact: id,
      version: target.shortHash,
      commit: made.shortId,
    });
    return made;
  };

  return { openVersion, restoreVersion };
}
