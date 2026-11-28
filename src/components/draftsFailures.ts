/**
 * What the Drafts panel's inline field says and logs when the backend refuses a
 * rename or a new folder (`DRP-drafts-panel.md` DRP-FR-11, DRP-FR-23,
 * DRP-FR-24).
 *
 * The refusal stays in the field, as a line of the panel's own content
 * (NTF-FR-TSRL). The author sees a sentence. The log record carries the code
 * alone, because a refusal can name a folder or a change.
 */
import { logWarn } from "../logging";

/** The inline operations of the panel that the backend can refuse. */
export type InlineOperation = "rename-draft" | "rename-folder" | "create-folder";

const KNOWN: readonly { prefix: string; code: string; sentence: string }[] = [
  { prefix: "already exists in this change", code: "prompt_exists", sentence: "The change already holds a file with that name." },
  { prefix: "a change name cannot be empty", code: "empty_name", sentence: "A change name cannot be empty." },
  { prefix: "invalid folder name", code: "invalid_folder_name", sentence: "That is not a valid folder name." },
  { prefix: "a folder called", code: "folder_exists", sentence: "A folder with that name is already here." },
  { prefix: "this folder is already called", code: "unchanged_name", sentence: "That is already the folder's name." },
  { prefix: "the changes root cannot be renamed", code: "root_rename", sentence: "The top folder cannot be renamed." },
];

const FALLBACK: Record<InlineOperation, string> = {
  "rename-draft": "The change could not be renamed.",
  "rename-folder": "The folder could not be renamed.",
  "create-folder": "The folder could not be created.",
};

function rawText(error: unknown): string {
  return String(error instanceof Error ? error.message : (error ?? ""))
    .replace(/^Error:\s*/, "")
    .trim();
}

/**
 * DRP-FR-11 / DRP-FR-23 / DRP-FR-24: the line the inline field shows for a
 * refused `operation`, and one WARN record with its code.
 */
export function inlineFailureText(operation: InlineOperation, error: unknown): string {
  const raw = rawText(error);
  const known = KNOWN.find((k) => raw.startsWith(k.prefix));
  const code = known?.code ?? (/^[a-z_]+$/.test(raw.split(":")[0]) ? raw.split(":")[0] : "unknown");
  logWarn(["frontend"], "drafts panel: inline change refused", { operation, code });
  return known?.sentence ?? FALLBACK[operation];
}
