/**
 * The routes into the Document tab
 * (`../../specifications/ui/DTV-document-text-viewer.md` DTV-FR-FOEG,
 * DTV-FR-JPNW; `CVP-conversation-presentation.md` CVP-FR-YITW).
 *
 * Registered by the shell rather than passed as props, as the change workspace
 * routes are: a link in a document and the reveal route of a discussion both
 * open a document several layers below the tab strip.
 *
 * Two requests wait for a Document tab: the discussion its column is asked to
 * select, and the heading a link asked it to show. The tab takes each when it
 * mounts or, where it is open, at once.
 */
import { logDebug } from "../logging";
import type { DocumentEntry } from "../types";

export interface DocumentRoutes {
  /** DPN-FR-CDFO: open a document as the Documents panel opens it. */
  open: (entry: DocumentEntry) => void;
  /** Open the document with this id, read from the collection. */
  openById: (documentId: string) => void;
}

let routes: DocumentRoutes | null = null;

/** Wire the routes to the running shell. Called as the shell mounts. */
export function configureDocumentRoutes(next: DocumentRoutes | null): void {
  routes = next;
}

/** DTV-FR-FOEG: open one document of the collection. */
export function openCollectionDocument(entry: DocumentEntry): void {
  if (!routes) {
    logDebug(["frontend"], "document route is not configured", {});
    return;
  }
  routes.open(entry);
}

/** CVP-FR-YITW: open the document with this id. */
export function openCollectionDocumentById(documentId: string): void {
  if (!routes) {
    logDebug(["frontend"], "document route is not configured", {});
    return;
  }
  routes.openById(documentId);
}

const wantedDiscussion = new Map<string, string>();
const wantedFragment = new Map<string, string>();
const listeners = new Set<() => void>();
let version = 0;

function emit(): void {
  version += 1;
  listeners.forEach((l) => l());
}

/** CVP-FR-YITW: ask the Document tab of `documentId` to select a discussion. */
export function requestDocumentDiscussion(documentId: string, discussionId: string): void {
  wantedDiscussion.set(documentId, discussionId);
  emit();
}

/** The discussion a Document tab is asked to select, taken once. */
export function takeDocumentDiscussion(documentId: string): string | null {
  const id = wantedDiscussion.get(documentId) ?? null;
  wantedDiscussion.delete(documentId);
  return id;
}

/** DTV-FR-FOEG: ask the Document tab of `documentId` to show a heading. */
export function requestDocumentFragment(documentId: string, fragment: string): void {
  wantedFragment.set(documentId, fragment);
  emit();
}

/** The heading a Document tab is asked to show, taken once. */
export function takeDocumentFragment(documentId: string): string | null {
  const fragment = wantedFragment.get(documentId) ?? null;
  wantedFragment.delete(documentId);
  return fragment;
}

export function subscribeDocumentRequests(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function documentRequestsVersion(): number {
  return version;
}

/** Tests only: forget every request and the routes. */
export function resetDocumentRoutes(): void {
  wantedDiscussion.clear();
  wantedFragment.clear();
  routes = null;
  version = 0;
}
