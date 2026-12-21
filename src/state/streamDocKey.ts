/**
 * The key of a document that an Editor tab edits in the working copy of a work
 * stream (`EDR-edit-redirect.md` EDR-FR-HVLA, `ERS-edit-redirect-session.md`
 * ERS-FR-DOWW).
 *
 * An edit session is keyed by one string. The same file from the active branch
 * and from a stream are two documents, so the stream document has a key of its
 * own: the stream id, a separator, and the project-relative path. The path
 * stays at the end of the key, so the name and the extension of the file read
 * from the key as they read from the path.
 */
const PREFIX = "stream:";
const SEPARATOR = "::";

export function streamDocKey(streamId: string, path: string): string {
  return `${PREFIX}${streamId}${SEPARATOR}${path}`;
}

export interface StreamDocKey {
  streamId: string;
  path: string;
}

/** The stream and the path a key names, or null for a key of the active branch. */
export function parseStreamDocKey(key: string): StreamDocKey | null {
  if (!key.startsWith(PREFIX)) return null;
  const rest = key.slice(PREFIX.length);
  const cut = rest.indexOf(SEPARATOR);
  if (cut <= 0) return null;
  return { streamId: rest.slice(0, cut), path: rest.slice(cut + SEPARATOR.length) };
}

/** The project-relative path of a document key, for either kind of key. */
export function pathOfDocKey(key: string): string {
  return parseStreamDocKey(key)?.path ?? key;
}

/** EDR-FR-XKWB: the label of a redirected tab. */
export function redirectedLabel(fileName: string, streamName: string): string {
  return `${fileName} · on stream ${streamName}`;
}

/** EDR-FR-XKWB: the tooltip and the accessible name of a redirected tab. */
export function redirectedTooltip(
  fileName: string,
  streamName: string,
  branch: string | null,
): string {
  const away = branch ? `, and not to ${branch}` : "";
  return `${fileName}: edits go to the stream ${streamName}${away}`;
}

/** EDR-FR-SIZE: the label of a redirected tab whose stream is removed. */
export function removedStreamLabel(fileName: string, streamName: string): string {
  return `${fileName} · stream ${streamName} removed`;
}
