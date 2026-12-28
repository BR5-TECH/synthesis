/**
 * EXD-FR-CDYS, EXD-FR-UDHD, EXD-FR-XNLZ: which file the Export dialog is open
 * on now, and the write that comes before it opens.
 *
 * A module store rather than React state, because two different surfaces open
 * the dialog — the action control of an Editor tab and the export request card
 * of a conversation — and the window draws it once, over both. The window tells
 * the store what to close before the dialog opens (SNV-FR-56), and which edit
 * sessions to write first.
 */
import { useSyncExternalStore } from "react";

import { loadExportPreference } from "../api";
import { getWindowProjectId } from "../api/invoke";
import { logInfo, logWarn } from "../logging";
import { showToast } from "./toasts";
import type {
  ExportDefaults,
  ExportFormat,
  ExportRequest,
  ExportSource,
  SurfaceDocumentName,
} from "../types";
import type { FlushResult } from "./editSessions/types";

/** What the store needs of an edit session store (EDT-FR-70). */
export interface ExportSessions {
  flush(artifactId: string, opts?: { force?: boolean }): Promise<FlushResult>;
  get(artifactId: string): { error: string | null } | undefined;
}

/** One opening of the dialog. */
export interface ExportDialogRequest {
  /** A new number for each opening, so each opening starts fresh. */
  id: number;
  /**
   * The project-relative path of the DOC artifact, or the file name of a
   * document of an agent surface (EXD-FR-ANGI).
   */
  path: string;
  /** DXP-FR-OWLQ: what the export reads. */
  source: ExportSource;
  /** EXD-FR-WSDJ: the project of the window when the dialog opened. */
  projectId: string | null;
  /** EXD-FR-IVAE: the format the dialog opens with. */
  format: ExportFormat;
  /**
   * EXD-FR-CHVX: the destination of the export preference, or `null`. Its
   * extension is the one of the preference and not always of `format`.
   */
  destination: string | null;
  /** EXD-FR-DHAN: the export request a card opened the dialog for. */
  request: ExportRequest | null;
  /** Where focus goes back when the dialog closes. */
  opener: HTMLElement | null;
  /** SDV-FR-SBAF: runs when the author closes the dialog, or the export ends in it. */
  onClosed: (() => void) | null;
}

/** Why the dialog closed. Only for the log. */
export type ExportCloseReason = "done" | "cancel" | "other-overlay" | "window";

let current: ExportDialogRequest | null = null;
let nextId = 1;
/** The number of the latest call that asked for the dialog. */
let latestCall = 0;
/** EXD-FR-DHAN / EXD-FR-OOTQ: what the mounted dialog does when another surface closes it. */
let closeHandler: { id: number; handle: () => void } | null = null;
let opening: (() => void) | null = null;
let shellSessions: ExportSessions | null = null;
const listeners = new Set<() => void>();

function emit(): void {
  for (const listener of [...listeners]) listener();
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function exportDialogRequest(): ExportDialogRequest | null {
  return current;
}

/** The dialog of the window, or `null` while it is closed. */
export function useExportDialogRequest(): ExportDialogRequest | null {
  return useSyncExternalStore(subscribe, exportDialogRequest, exportDialogRequest);
}

/** SNV-FR-56: set what the window closes before the dialog opens. */
export function setExportDialogOpening(next: (() => void) | null): void {
  opening = next;
}

/** EDT-FR-70: set the edit sessions a card writes before the dialog opens. */
export function setExportSessions(next: ExportSessions | null): void {
  shellSessions = next;
}

/**
 * EXD-FR-DHAN / EXD-FR-OOTQ: the mounted dialog of opening `id` sets what it
 * does when another overlay or the window closes it, and clears it with `null`.
 *
 * The store calls it from the close path, and not the dialog from an effect
 * cleanup, because React can run a cleanup on a dialog that stays mounted.
 */
export function setExportDialogCloseHandler(id: number, handle: (() => void) | null): void {
  if (handle !== null) closeHandler = { id, handle };
  else if (closeHandler?.id === id) closeHandler = null;
}

/** The reason a write that failed gives the author (EXD-FR-CBIW). */
function saveFailure(result: FlushResult, sessions: ExportSessions, path: string): string {
  if (result.blocked === "conflict") {
    return "The file changed on disk. Choose which version to keep, then export again.";
  }
  return sessions.get(path)?.error ?? "The document could not be saved.";
}

/** EXD-FR-CHVX: the export preference, or `null` when none loads. */
async function preferenceFor(
  projectId: string | null,
  path: string,
): Promise<ExportDefaults | null> {
  try {
    return await loadExportPreference(projectId, path);
  } catch {
    // The backend logs the typed error (DXP-FR-KQWT).
    logWarn(["frontend"], "export preference did not load");
    return null;
  }
}

/**
 * EXD-FR-CDYS / EXD-FR-UDHD: write the file's buffer at once, and open the
 * dialog only when that write succeeds. A write that fails opens nothing and
 * shows its error in a toast (EXD-FR-CBIW). Resolves whether the dialog opened.
 */
export async function openExportDialog(
  path: string,
  options: {
    format?: ExportFormat;
    request?: ExportRequest | null;
    sessions?: ExportSessions;
    opener?: HTMLElement | null;
    /** EXD-FR-ANGI: a document of an agent surface, which has no buffer to write. */
    surface?: SurfaceDocumentName;
    onClosed?: () => void;
    /** Read before the dialog opens. False opens nothing. */
    stillWanted?: () => boolean;
  } = {},
): Promise<boolean> {
  const projectId = getWindowProjectId();
  const call = ++latestCall;
  const sessions = options.surface ? null : (options.sessions ?? shellSessions);
  if (sessions) {
    let result: FlushResult;
    try {
      result = await sessions.flush(path);
    } catch {
      result = { ok: false, blocked: "error", artifactId: path };
    }
    if (!result.ok) {
      logWarn(["frontend"], "export did not open: the document was not saved", {
        blocked: result.blocked ?? "error",
        fromRequest: options.request != null,
      });
      showToast(
        {
          key: "document-export-save",
          level: "Error",
          title: "Could not export the document",
          body: saveFailure(result, sessions, path),
          address: null,
        },
        { priority: true },
      );
      return false;
    }
  }
  const preference = await preferenceFor(projectId, path);
  // The window can show another project now, or the author can have asked for
  // another document. The dialog then belongs to that project or that call.
  if (
    call !== latestCall ||
    getWindowProjectId() !== projectId ||
    options.stillWanted?.() === false
  ) {
    logInfo(["frontend"], "export dialog did not open: a later action replaced it");
    return false;
  }
  // SNV-FR-56: the dialog is one of the window's mutually exclusive overlays.
  opening?.();
  // EXD-FR-DHAN: a dialog that is still open ends its request before the new one.
  if (current !== null) closeExportDialog("other-overlay");
  current = {
    id: nextId++,
    path,
    source: options.surface ?? { path },
    projectId,
    format: options.format ?? options.request?.format ?? preference?.format ?? "pdf",
    destination: preference?.destination ?? null,
    request: options.request ?? null,
    opener: options.opener ?? null,
    onClosed: options.onClosed ?? null,
  };
  logInfo(["frontend"], "export dialog opened", {
    fromRequest: options.request != null,
  });
  emit();
  return true;
}

/**
 * Close the dialog. EXD-FR-OOTQ: another overlay and the window close it also
 * while an export runs. The export continues, and the dialog's close handler
 * ends a request when the export ends (EXD-FR-DHAN).
 */
export function closeExportDialog(reason: ExportCloseReason): void {
  if (current === null) return;
  const { opener, onClosed } = current;
  const handler = closeHandler?.id === current.id ? closeHandler : null;
  current = null;
  if (handler !== null) closeHandler = null;
  if (reason === "other-overlay" || reason === "window") handler?.handle();
  emit();
  if (reason === "done" || reason === "cancel") {
    opener?.focus?.();
    onClosed?.();
  }
}

/** Test support: forget every opening and every registration. */
export function resetExportDialogForTest(): void {
  current = null;
  closeHandler = null;
  opening = null;
  shellSessions = null;
  nextId = 1;
  emit();
}
