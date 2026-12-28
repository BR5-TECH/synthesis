/**
 * File → Save, Save All, and the two find accelerators (SNV-FR-28 .. SNV-FR-31,
 * SNV-FR-43): what each of them is enabled over, and what each of them does.
 *
 * Held together because they answer one question between them — what the active
 * tab owns. Save writes it, Save All writes everything like it, and Find is
 * scoped to the ones that present a searchable surface; a tab type added later
 * has to be reflected in all three or the menu and the accelerator disagree.
 *
 * Plain closures rather than a hook: the stores and the strip stay owned by
 * `useShellSession`, and so do the two effects that push the enablement to the
 * native menu.
 */
import { logDebug } from "../../logging";
import type { EditSessionStore, FlushResult } from "../../state/editSessions";
import type { FlowSessionStore } from "../../state/flowSessions";
import type { TaskSessionStore } from "../../state/taskSessions";
import type { SpecMapSessionStore } from "../../state/specMap/session";
import { nextFindForm, type FindForm } from "../../state/findState";
import { isSurfaceDocumentViewOpen, toggleSurfaceDocumentFind } from "../../state/surfaceDocument";
import { toggleViewFind } from "../../state/viewFind";
import { documentReaderSessions, documentSessionKey } from "../../state/documentReader";
import type { Tab } from "../../types";

export interface SaveActionDeps {
  /** The active tab, or undefined when the strip holds none by that id. */
  activeSaveTab: Tab | undefined;
  sessions: EditSessionStore;
  flows: FlowSessionStore;
  tasks: TaskSessionStore;
  /** SMP-FR-SWUL: the map session, whose Delivery lens can hold a dirty Flow. */
  specMap?: SpecMapSessionStore;
  focusBlocker: (artifactId: string) => void;
  focusTask: (taskId: string) => void;
}

export interface SaveActions {
  saveEnabled: boolean;
  saveAllEnabled: boolean;
  findEnabled: boolean;
  findReplaceEnabled: boolean;
  requestSave: () => Promise<void>;
  requestSaveAll: () => Promise<void>;
  requestFind: (requested: FindForm) => void;
}

export function createSaveActions(deps: SaveActionDeps): SaveActions {
  const { activeSaveTab, sessions, flows, tasks, specMap, focusBlocker, focusTask } =
    deps;
  /**
   * SMP-FR-SWUL / SNV-FR-GNQB: while the Delivery lens shows a Flow file, Save
   * treats the Map tab as a Flow tab of that file.
   */
  const mapSaveTarget = activeSaveTab?.kind === "map" && specMap ? specMap : null;

  // The content File → Save acts on: the active tab's, when that tab owns
  // something savable (SNV-FR-28). Every other tab type — Dashboard, Search
  // results, History detail, Global settings, Project settings — owns none, so
  // it has no artifact id and yields no target.
  const saveTarget = activeSaveTab?.artifactId
    ? { flow: activeSaveTab.kind === "flow", id: activeSaveTab.artifactId }
    : null;
  /**
   * NAW-FR-13: a New Artifact tab owns savable content too — its task's files.
   * It carries `taskId` rather than `artifactId` (a task is not a file), so it
   * needs its own target rather than falling into the branch above.
   */
  const taskSaveTarget = activeSaveTab?.draftId ?? null;

  /**
   * SNV-FR-28: Save is enabled only when the active tab holds unsaved changes to
   * content it owns — a dirty Editor tab (EDT-FR-04) or a dirty Flow tab
   * (FLO-FR-26). Everything else greys it out, including a clean editable tab.
   */
  const saveEnabled = mapSaveTarget
    ? mapSaveTarget.deliveryDirty()
    : saveTarget
    ? saveTarget.flow
      ? !!flows.get(saveTarget.id)?.dirty
      : !!sessions.get(saveTarget.id)?.dirty
    : taskSaveTarget
      ? tasks.isDirty(taskSaveTarget)
      : false;

  /**
   * SNV-FR-30: Save All is enabled whenever anything in the project is unsaved,
   * whichever tab happens to be active — and greyed out when nothing is.
   */
  const saveAllEnabled =
    sessions.dirtyIds().length > 0 ||
    flows.dirtyIds().length > 0 ||
    tasks.dirtyIds().length > 0;

  /**
   * SNV-FR-43 / SNV-FR-LMSB / SNV-FR-DXPS: what ⌘F and ⌘R reach in the active
   * tab, and so whether each Edit-menu item is enabled.
   *
   * - `edit`: a document with an edit session — an Editor tab, or a task's
   *   live prompt (NAW-FR-57). Its find state lives on that session
   *   (EFR-FR-GBJT). `replace` says whether Find & Replace is offered: a task
   *   its graduation holds shows a read-only Editor that finds only
   *   (EFR-FR-VSHV).
   * - `view`: a read-only view — a task's past version, a task preview, a
   *   Document, an OpenSpec change, or a Diff tab. Its view Find panel keeps
   *   its state per tab (EFR-FR-SROU, EFR-FR-DTSD) and offers Find only.
   *
   * Every other tab has no target, which greys both items out and so makes ⌘F
   * and ⌘R do nothing on a Dashboard or a Flow tab (FLO-FR-13).
   *
   * The target names the store the panel's state hangs off as well as the key
   * within it, because a task's prompt is edited in its own session store.
   */
  type FindTarget =
    | { kind: "edit"; store: EditSessionStore; id: string; replace: boolean }
    | { kind: "view"; tabId: string }
    | { kind: "document"; documentId: string };
  const findTarget: FindTarget | null = (() => {
    const tab = activeSaveTab;
    if (!tab) return null;
    if (tab.kind === "editor" && tab.artifactId) {
      return { kind: "edit", store: sessions, id: tab.artifactId, replace: true };
    }
    if (tab.kind === "draft" && tab.draftId) {
      // NAW-FR-57 / NAW-FR-LUYC: the tab answers for its own task.
      const surface = tasks.findSurface(tab.draftId);
      if (surface === "view") return { kind: "view", tabId: tab.id };
      const id = tasks.searchTarget(tab.draftId);
      return id === null
        ? null
        : { kind: "edit", store: tasks.docs, id, replace: surface === "edit" };
    }
    if (tab.kind === "document" && tab.documentId) {
      // DTV-FR-THOH: the reader is a read-only Editor, so its own Find panel
      // opens (EFR-FR-VSHV). The session is found when the request comes,
      // because the text loads after the tab opens.
      return { kind: "document", documentId: tab.documentId };
    }
    if (
      tab.kind === "taskPreview" ||
      tab.kind === "openspecChange" ||
      tab.kind === "diff"
    ) {
      // A PDF tab is a `pdf` kind with its own search (PDV), so it is not here.
      return { kind: "view", tabId: tab.id };
    }
    return null;
  })();
  const findEnabled = findTarget !== null;
  const findReplaceEnabled = findTarget?.kind === "edit" && findTarget.replace;

  /**
   * SNV-FR-KVPO / EFR-FR-AYNZ / EFR-FR-BJUY / EFR-FR-SOQM: route a find
   * accelerator to the active tab's own panel. The menu does exactly what the
   * accelerator does because it is the same call.
   */
  const requestFind = (requested: FindForm) => {
    // One record per request either way, and none of them carries what the
    // author typed: the query is their own content, so what is recorded is the
    // form asked for, the kind of tab it reached, and the outcome.
    const tabKind = activeSaveTab?.kind ?? "none";
    // SDV-FR-CWGF: the document view covers the tab, so Find is for the view.
    if (isSurfaceDocumentViewOpen()) {
      if (requested === "find") toggleSurfaceDocumentFind();
      logDebug(["frontend"], "find request routed to the document view", { requested });
      return;
    }
    if (findTarget?.kind === "view") {
      // EFR-FR-SOQM: ⌘R opens nothing over a read-only view.
      if (requested === "replace") {
        logDebug(["frontend"], "find request opened no panel", {
          requested,
          tabKind,
          reason: "read-only view",
        });
        return;
      }
      const form = toggleViewFind(findTarget.tabId);
      logDebug(["frontend"], "view find panel routed to the active tab", {
        requested,
        tabKind,
        form: form ?? "closed",
      });
      return;
    }
    if (findTarget?.kind === "document") {
      const id = documentSessionKey(findTarget.documentId);
      if (requested === "replace" || id === null) {
        logDebug(["frontend"], "find request opened no panel", {
          requested,
          tabKind,
          reason: id === null ? "no searchable surface" : "read-only surface",
        });
        return;
      }
      const held = documentReaderSessions.get(id)?.find.form ?? null;
      const form = nextFindForm(held === "replace" ? "find" : held, requested);
      logDebug(["frontend"], "find panel routed to the active tab", {
        requested,
        tabKind,
        form: form ?? "closed",
      });
      documentReaderSessions.setFind(id, { form });
      return;
    }
    const session = findTarget ? findTarget.store.get(findTarget.id) : undefined;
    // EFR-FR-HLGY: while a modal blocks the tab both panels are inert, so the
    // accelerator opens nothing there either. EFR-FR-VSHV: a read-only Editor
    // opens no Find & Replace.
    if (!findTarget || session?.conflict || (requested === "replace" && !findTarget.replace)) {
      logDebug(["frontend"], "find request opened no panel", {
        requested,
        tabKind,
        reason: !findTarget
          ? "no searchable surface"
          : session?.conflict
            ? "surface blocked"
            : "read-only surface",
      });
      return;
    }
    // A read-only Editor renders a held Find & Replace form as Find
    // (EFR-FR-VSHV), so ⌘F toggles from what the author sees.
    const held = session?.find.form ?? null;
    const shown = !findTarget.replace && held === "replace" ? "find" : held;
    const form = nextFindForm(shown, requested);
    logDebug(["frontend"], "find panel routed to the active tab", {
      requested,
      tabKind,
      form: form ?? "closed",
    });
    findTarget.store.setFind(findTarget.id, { form });
  };

  /**
   * SNV-FR-29: File → Save writes exactly the active tab's content and nothing
   * else — the artifact through the Editor's guarded write path (EDT-FR-34), or
   * the Flow's serialized document through `"save artifact contents"`
   * (FLO-FR-27). A blocked write leaves its modal, confirmation, or error on the
   * tab the user is already looking at.
   *
   * Gated on the same condition that greys the menu item, so a Save that arrived
   * anyway cannot write content the user was told was not savable.
   */
  const requestSave = async () => {
    if (!saveEnabled) return;
    if (mapSaveTarget) {
      await mapSaveTarget.saveDelivery();
      return;
    }
    if (taskSaveTarget) {
      await tasks.flush(taskSaveTarget);
      return;
    }
    if (!saveTarget) return;
    // SNV-FR-29 / EDT-FR-70: not forced. Save is enabled only while the tab holds
    // a write that has not landed (SNV-FR-28), so "whatever the buffer holds"
    // and "what is outstanding" are the same thing — and forcing would write a
    // second time when the tab's own rest elapsed between the keypress and this
    // running.
    if (saveTarget.flow) await flows.flush(saveTarget.id);
    else await sessions.flush(saveTarget.id);
  };

  /**
   * SNV-FR-31 / EDT-FR-35 / EDT-FR-36: File → Save All writes every artifact and
   * every Flow holding unsaved changes, whether or not it has an open tab.
   * A blocked write does not stop the sweep — the rest still land — and the
   * first blocker is focused afterwards so the user can resolve it and invoke
   * Save All again.
   */
  const requestSaveAll = async () => {
    // Both id lists are snapshotted before their loop, so a flush mutating the
    // store cannot shorten the sweep out from under it.
    let firstBlock: FlushResult | null = null;
    for (const id of sessions.dirtyIds()) {
      const res = await sessions.flush(id);
      if (!res.ok && !firstBlock) firstBlock = res;
    }
    for (const id of flows.dirtyIds()) {
      const res = await flows.flush(id);
      if (!res.ok && !firstBlock) firstBlock = res;
    }
    // NAW-FR-12: a dirty task is in the sweep whether or not its tab is open.
    let firstTaskBlock: string | null = null;
    for (const id of tasks.dirtyIds()) {
      const res = await tasks.flush(id);
      if (!res.ok && !firstTaskBlock) firstTaskBlock = id;
    }
    if (firstBlock?.artifactId) focusBlocker(firstBlock.artifactId);
    else if (firstTaskBlock) focusTask(firstTaskBlock);
  };

  return {
    saveEnabled,
    saveAllEnabled,
    findEnabled,
    findReplaceEnabled,
    requestSave,
    requestSaveAll,
    requestFind,
  };
}
