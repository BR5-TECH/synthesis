/**
 * Which view the discussion column of each Editor tab shows
 * (`DDS-draft-discussion.md` DDS-FR-BYRP, DDS-FR-OUBJ): **Project**, the
 * Dashboard conversation, or **This document**, the threads of the file. A
 * document that opens from the Dashboard shows **Project**. The choice of a
 * file is kept until the project closes.
 */
import { useSyncExternalStore } from "react";

export type EditorView = "project" | "document";

let views: ReadonlyMap<string, EditorView> = new Map();
const listeners = new Set<() => void>();

const emit = () => listeners.forEach((listener) => listener());

export function setEditorView(path: string, view: EditorView): void {
  if ((views.get(path) ?? "document") === view && views.has(path)) return;
  views = new Map(views).set(path, view);
  emit();
}

/** DSD-FR-RKKA: the document opens in its tab with the conversation of the Dashboard. */
export const requestProjectView = (path: string): void => setEditorView(path, "project");

export const editorViewOf = (path: string): EditorView => views.get(path) ?? "document";

export function resetEditorViews(): void {
  if (views.size === 0) return;
  views = new Map();
  emit();
}

export function useEditorView(path: string): EditorView {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    },
    () => editorViewOf(path),
    () => editorViewOf(path),
  );
}
