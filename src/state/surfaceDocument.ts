/**
 * The document view of a conversation (`SDV-surface-document-view.md`): which
 * report the window shows now, its save dialog, and what opens again after a
 * dialog of the view closes.
 *
 * A module store, on the terms of the Export dialog: a document card opens the
 * view from inside a conversation, and the window draws it once, over every
 * surface. The shell tells the store what to close before the view opens
 * (SNV-FR-56).
 */
import { useSyncExternalStore } from "react";

import { saveSurfaceDocument as saveInProject } from "../api";
import { logInfo, logWarn } from "../logging";
import type { TreeNode } from "../types";
import type { DocumentTransport } from "./documentTransport";
import { EditSessionStore } from "./editSessions";
import { openExportDialog } from "./exportDialog";
import { runMainBranchWrite, WRITE_CANCELLED } from "./mainBranchWrite";
import { forgetTabScroll } from "./tabScroll";

/** AUI-FR-KVWC: one document of an agent surface, as its card holds it. */
export interface SurfaceDocument {
  surfaceId: string;
  componentId: string;
  title: string;
  source: string;
}

/** SDV-FR-JUWO: what the save dialog holds. */
export interface SaveDraft {
  /** A folder of the project, or the empty string for its root. */
  location: string;
  name: string;
  error: string | null;
  saving: boolean;
}

export interface SurfaceDocumentRequest {
  /** A new number for each opening of the view. */
  id: number;
  document: SurfaceDocument;
  /** SDV-FR-OYRC: the card, whose View control takes the focus back. */
  card: HTMLElement | null;
  /** SDV-FR-OTNY: opens the host again that the view took the place of. */
  reopen: (() => void) | null;
  /** The save dialog, which stands in the place of the view. */
  save: SaveDraft | null;
}

/** Why the view closed. */
export type SurfaceDocumentClose =
  | "close"
  | "escape"
  | "link"
  | "saved"
  | "other-overlay"
  | "window";

let current: SurfaceDocumentRequest | null = null;
let nextId = 1;
let opening: (() => void) | null = null;
let focusReturn: HTMLElement | null = null;
/**
 * SDV-FR-XSVC: the opening whose save goes on after the confirmation of a write
 * took the place of its dialog. Each later close request ends it, because
 * another overlay or another project then has the window.
 */
let displaced: number | null = null;
const listeners = new Set<() => void>();

/** The key of the one session that the view reads. Its ending makes it Markdown. */
export const SURFACE_DOCUMENT_KEY = "surface-document.md";

const readOnlyTransport: DocumentTransport = {
  load: async () => ({ body: current?.document.source ?? "", checksum: "" }),
  save: () => Promise.reject(new Error("a document of a conversation is read-only")),
  watchesExternalChanges: false,
  readOnly: true,
};

/** SDV-FR-LGNV, SDV-FR-LCWQ: the session of the view. Nothing in it is written. */
export const surfaceDocumentSessions = new EditSessionStore(readOnlyTransport, false);

function emit(): void {
  for (const listener of [...listeners]) listener();
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function surfaceDocumentRequest(): SurfaceDocumentRequest | null {
  return current;
}

export function useSurfaceDocumentRequest(): SurfaceDocumentRequest | null {
  return useSyncExternalStore(subscribe, surfaceDocumentRequest, surfaceDocumentRequest);
}

/** Whether the view itself shows, and not its save dialog. */
export function isSurfaceDocumentViewOpen(): boolean {
  return current !== null && current.save === null;
}

export function useSurfaceDocumentViewOpen(): boolean {
  return useSyncExternalStore(subscribe, isSurfaceDocumentViewOpen, isSurfaceDocumentViewOpen);
}

/** SNV-FR-56: set what the window closes before the view opens. */
export function setSurfaceDocumentOpening(next: (() => void) | null): void {
  opening = next;
}

function show(request: Omit<SurfaceDocumentRequest, "id">): void {
  opening?.();
  focusReturn = null;
  displaced = null;
  current = { ...request, id: nextId++ };
  emit();
}

/** SDV-FR-JEQZ: open the view from a document card. */
export function openSurfaceDocument(
  document: SurfaceDocument,
  card: HTMLElement | null,
  reopen: (() => void) | null = null,
): void {
  // SDV-FR-LGNV: each opening from a card starts in the rich view, at the top.
  surfaceDocumentSessions.forget(SURFACE_DOCUMENT_KEY);
  forgetTabScroll(SURFACE_DOCUMENT_KEY);
  surfaceDocumentSessions.adoptLoad(SURFACE_DOCUMENT_KEY, document.source, "");
  show({ document, card, reopen, save: null });
  logInfo(["frontend"], "document view opened", { surfaceId: document.surfaceId });
}

export function closeSurfaceDocument(reason: SurfaceDocumentClose): void {
  const request = current;
  displaced = null;
  if (request === null) return;
  const byAuthor = reason === "close" || reason === "escape";
  current = null;
  focusReturn = byAuthor
    ? (request.card?.querySelector<HTMLElement>(".surface-document-card__view") ?? null)
    : null;
  logInfo(["frontend"], "document view closed", {
    surfaceId: request.document.surfaceId,
    reason,
  });
  emit();
  if (byAuthor) request.reopen?.();
}

/** SDV-FR-OYRC: the control that takes the focus after the author closed the view. */
export function takeSurfaceDocumentFocus(): HTMLElement | null {
  const control = focusReturn;
  focusReturn = null;
  return control;
}

/** SDV-FR-CWGF: ⌘F opens the Find panel of the view, and closes an open one. */
export function toggleSurfaceDocumentFind(): void {
  const open = isSurfaceDocumentFindOpen();
  surfaceDocumentSessions.setFind(SURFACE_DOCUMENT_KEY, { form: open ? null : "find" });
}

export function isSurfaceDocumentFindOpen(): boolean {
  return (surfaceDocumentSessions.get(SURFACE_DOCUMENT_KEY)?.find.form ?? null) !== null;
}

const NAME_LIMIT = 80;

/** SDV-FR-SHUN: the file name that a title gives. */
export function fileNameOf(title: string): string {
  const words = title.toLowerCase().replace(/[^\p{L}\p{M}\p{N}]+/gu, "-");
  const cut = [...words.replace(/^-+/, "")].slice(0, NAME_LIMIT).join("").replace(/-+$/, "");
  return `${cut === "" ? "document" : cut}.md`;
}

/** SDV-FR-HXGI: whether a name can be saved. */
export function isSavableName(name: string): boolean {
  const trimmed = name.trim();
  return trimmed !== "" && !/[/\\]/.test(trimmed);
}

/** SDV-FR-JUWO: the save dialog, in the place of the view. */
export function showSaveDialog(): void {
  if (current === null || current.save !== null) return;
  const name = fileNameOf(current.document.title);
  current = { ...current, save: { location: "", name, error: null, saving: false } };
  emit();
}

export function changeSaveDraft(change: Partial<Pick<SaveDraft, "location" | "name">>): void {
  if (current?.save == null || current.save.saving) return;
  current = { ...current, save: { ...current.save, ...change, error: null } };
  emit();
}

/** SDV-FR-SYSU: the view, in the place of the save dialog. */
export function cancelSaveDialog(): void {
  if (current?.save == null || current.save.saving) return;
  current = { ...current, save: null };
  emit();
}

/** SDV-FR-XSVC: what the author reads for each typed error of a save. */
export function saveErrorText(code: string): string {
  switch (code) {
    case "already_exists":
      return "This folder has a file with this name already. Give another name.";
    case "invalid_name":
      return "This name is not valid. Give a name that ends in .md.";
    case "outside_project":
      return "The document cannot be saved in this folder. Choose another one.";
    case "surface_not_found":
    case "document_not_found":
      return "This document is not available any more.";
    case "no_project_open":
      return "No project is open.";
    default:
      return "The document could not be saved. Try again.";
  }
}

const KNOWN_CODES = new Set([
  "already_exists",
  "invalid_name",
  "outside_project",
  "surface_not_found",
  "document_not_found",
  "no_project_open",
  "write_failed",
]);

/** SDV-FR-ORCD, SDV-FR-XSVC: save, and give the new file to `onSaved`. */
export async function saveSurfaceDocument(onSaved: (node: TreeNode) => void): Promise<void> {
  const mine = current;
  if (mine?.save == null || mine.save.saving || !isSavableName(mine.save.name)) return;
  const typed = mine.save.name.trim();
  const name = /\.md$/i.test(typed) ? typed : `${typed}.md`;
  const { surfaceId, componentId } = mine.document;
  const location = mine.save.location === "" ? null : mine.save.location;
  current = { ...mine, save: { ...mine.save, error: null, saving: true } };
  emit();
  const isOpen = () => current?.id === mine.id;
  /** The dialog as the author left it, with the reason of a failure. */
  const back = (error: string | null) => {
    const save = { ...mine.save!, error, saving: false };
    if (isOpen()) {
      current = { ...mine, save };
      emit();
    } else if (error !== null && displaced === mine.id) {
      show({ ...mine, save });
    }
  };
  try {
    // The confirmation of a write to a main branch takes the place of the
    // dialog (SNV-FR-56), so the save goes on without it. A failure brings the
    // dialog back.
    const node = await runMainBranchWrite("create_artifact", () => {
      if (!isOpen()) displaced = mine.id;
      return saveInProject({ surfaceId, componentId, location, name });
    });
    if (node === WRITE_CANCELLED) {
      back(null);
      return;
    }
    logInfo(["frontend"], "document saved in the project", { surfaceId });
    // The window can show another overlay or another project now. The file is
    // there, and nothing of it opens over what the author does.
    const here = isOpen() || displaced === mine.id;
    if (isOpen()) closeSurfaceDocument("saved");
    displaced = null;
    if (here) onSaved(node);
  } catch (e) {
    const code = e instanceof Error ? e.message : String(e);
    logWarn(["frontend"], "document was not saved in the project", {
      surfaceId,
      error: KNOWN_CODES.has(code) ? code : "other",
    });
    back(saveErrorText(code));
  }
}

/** SDV-FR-SBAF: the Export dialog, in the place of the view. */
export function exportSurfaceDocument(): void {
  const mine = current;
  if (mine === null) return;
  const { surfaceId, componentId, title } = mine.document;
  void openExportDialog(fileNameOf(title), {
    surface: { surfaceId, componentId },
    // The author can close the view while the dialog gets its defaults.
    stillWanted: () => current?.id === mine.id,
    // SDV-FR-GKMM: the session of the view stays, with its mode and its place.
    onClosed: () => show({ ...mine, save: null }),
  });
}

/** Test support: forget the view and each registration. */
export function resetSurfaceDocumentForTest(): void {
  current = null;
  opening = null;
  focusReturn = null;
  displaced = null;
  nextId = 1;
  surfaceDocumentSessions.forget(SURFACE_DOCUMENT_KEY);
  forgetTabScroll(SURFACE_DOCUMENT_KEY);
  emit();
}
