import * as api from "../api";
import { isStreamRemoved } from "./editRedirect";
import { parseStreamDocKey } from "./streamDocKey";

/**
 * How an `EditSessionStore` reads and writes the documents it holds state for.
 *
 * The Editor is one editing surface over Markdown, and `NAW-new-artifact.md`
 * NAW-FR-11 requires a task file to be edited in exactly that surface — the
 * same two modes, the same toolbar, the same find panels — rather than in a
 * lookalike. The only thing that actually differs between an artifact and a
 * task file is which two backend operations move the bytes, so that is the one
 * thing this abstraction lifts out. Everything above it — the buffer, the dirty
 * flag, the undo history, the mode, the find state, the flush-before-teardown
 * path — is identical and shared.
 */
export interface DocumentTransport {
  /** Read a document's current bytes and the checksum of them. */
  load(id: string): Promise<{ body: string; checksum: string }>;
  /**
   * Overwrite a document; returns the checksum of the bytes written. `base` is the
   * text that the body comes from. With `joined`, the file holds the body and a change
   * that something else made since then (DRS-FR-VWNK).
   */
  save(id: string, body: string, base?: string | null): Promise<{ checksum: string; joined?: boolean }>;
  /**
   * Whether `"artifact changed externally"` describes documents in this store.
   *
   * True for artifacts, which the project watcher reports on (EXC-FR-LKHZ). False
   * for tasks: nothing watches `.synthesis/drafts/`, and the ids in that event
   * are project-relative paths — a task key could collide with one and raise a
   * divergence modal over an unrelated file's change.
   */
  readonly watchesExternalChanges: boolean;
  /**
   * DTV-FR-THTI: the store's documents are never written. A read-only store
   * has no branch guard to read (EDT-FR-QXEK), because no edit reaches it.
   */
  readonly readOnly?: boolean;
  /**
   * EDR-FR-JZVG: the store holds files of the code branch, so the first change
   * on a main branch may be redirected to a stream.
   */
  readonly redirects?: boolean;
  /**
   * MBW-FR-QWNS / EDT-FR-UPNU: the store saves into the synthesis root and
   * never into the author's branch, so its editor reads no branch write guard
   * and holds no change. Absent means that the edits are guarded.
   */
  readonly writesSynthesis?: boolean;
}

/**
 * EXC-FR-WCOM / EDT-FR-31: the project's own artifacts. A key of a stream
 * document (`streamDocKey.ts`) loads and saves in the working copy of that
 * stream (ERS-FR-DOWW, EDR-FR-PUCS, EDR-FR-DNJO).
 */
export const artifactTransport: DocumentTransport = {
  load: (id) => {
    const stream = parseStreamDocKey(id);
    return stream
      ? api.loadArtifactContentsById(stream.path, stream.streamId)
      : api.loadArtifactContentsById(id);
  },
  save: (id, body) => {
    const stream = parseStreamDocKey(id);
    if (!stream) return api.saveArtifactContents(id, body);
    // EDR-FR-SIZE: a tab of a removed stream writes nothing.
    if (isStreamRemoved(stream.streamId)) {
      return Promise.reject(
        new Error("The stream of this tab is removed. Nothing is written. Copy the text out of the tab."),
      );
    }
    return api.saveArtifactContents(stream.path, body, stream.streamId);
  },
  watchesExternalChanges: true,
  redirects: true,
};

/**
 * A task file's identity in a store: the task it belongs to and its
 * task-relative path within it.
 *
 * Joined with `/` and split at the *first* one. A task id is a bare token of
 * `[A-Za-z0-9_-]` (`is_valid_task_id` in `tasks.rs`) so it holds no separator
 * of its own, which is what makes the split unambiguous however deeply the file
 * is nested.
 */
export function taskDocKey(taskId: string, path: string): string {
  return `${taskId}/${path}`;
}

export function parseTaskDocKey(key: string): { taskId: string; path: string } {
  const cut = key.indexOf("/");
  // A key with no separator names no file. Returning an empty path rather than
  // throwing keeps the failure on the backend's validation, which reports it as
  // an error the surface shows, instead of taking down a render.
  if (cut === -1) return { taskId: key, path: "" };
  return { taskId: key.slice(0, cut), path: key.slice(cut + 1) };
}

/** NAW-FR-11 / NAW-FR-13: task files, edited in the same surface artifacts are. */
export const taskTransport: DocumentTransport = {
  load: (key) => {
    const { taskId, path } = parseTaskDocKey(key);
    return api.loadTaskFileContents(taskId, path);
  },
  save: (key, body, base) => {
    const { taskId, path } = parseTaskDocKey(key);
    return api.saveTaskFileContents(taskId, path, body, base);
  },
  watchesExternalChanges: false,
  writesSynthesis: true,
};
