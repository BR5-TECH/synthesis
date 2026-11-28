/**
 * What the Project panel says and logs when a file operation of its context
 * menu fails (`LCM-library-context-menu.md` LCM-FR-02, LCM-FR-03, LCM-FR-04,
 * `NTF-notifications.md` NTF-FR-TSRL).
 *
 * The backend answers a typed contract string, or the text of a file system
 * error that can carry an absolute path. The author sees a sentence, and the
 * log record carries the code alone, never a path.
 */
import * as api from "../../api";
import { logWarn } from "../../logging";
import { showToast } from "../../state/toasts";

/** The operations of the menu that report a failure. */
export type LibraryOperation = "assign_type" | "clear_type" | "delete" | "rename" | "paste";

/** The typed codes and error prefixes the panel knows, in match order. */
const KNOWN_CODES: readonly { code: string; sentence: string }[] = [
  { code: api.ERR_NOT_EMPTY, sentence: "The folder is not empty." },
  { code: "destination already exists", sentence: "An item with that name is already there." },
  { code: "already exists", sentence: "An item with that name is already there." },
  { code: api.ERR_PATH_NOT_FOUND, sentence: "The item is no longer on disk." },
  { code: "file not found", sentence: "The item is no longer on disk." },
  { code: "path escapes project root", sentence: "The item is not inside the project." },
  { code: "invalid name", sentence: "The name is not a valid file or folder name." },
  { code: api.ERR_UNCHANGED_NAME, sentence: "The item already has that name." },
  { code: "not a directory", sentence: "The destination is not a folder." },
];

function rawText(error: unknown): string {
  return String(error instanceof Error ? error.message : (error ?? ""))
    .replace(/^Error:\s*/, "")
    .trim();
}

/** The typed code of a failure, for a log record. An untyped failure is `unknown`. */
export function libraryFailureCode(error: unknown): string {
  const raw = rawText(error);
  return KNOWN_CODES.find((k) => raw.startsWith(k.code))?.code ?? "unknown";
}

/** The cause of a failure, in words. An untyped failure has a general sentence. */
export function libraryFailureCause(error: unknown): string {
  const raw = rawText(error);
  return (
    KNOWN_CODES.find((k) => raw.startsWith(k.code))?.sentence ??
    "The file system refused the change."
  );
}

const TITLES: Record<Exclude<LibraryOperation, "paste">, string> = {
  assign_type: "Type not assigned",
  clear_type: "Type not cleared",
  delete: "Item not deleted",
  rename: "Item not renamed",
};

/** One WARN record. It names the operation and the code, never a path. */
function logFailure(operation: LibraryOperation, error: unknown): void {
  logWarn(["frontend"], "project panel: file operation failed", {
    operation,
    code: libraryFailureCode(error),
  });
}

/**
 * NTF-FR-TSRL: a failed assign, clear, delete, or rename is the outcome of an
 * action of the author, so it is an Error toast. The tree stays as it was.
 */
export function reportLibraryFailure(
  operation: Exclude<LibraryOperation, "paste">,
  error: unknown,
): void {
  logFailure(operation, error);
  showToast(
    {
      key: `library-${operation}-failed`,
      level: "Error",
      title: TITLES[operation],
      body: libraryFailureCause(error),
      address: null,
    },
    { priority: true },
  );
}

/** LCM-FR-03: a failed Paste is said inline in the panel. Answers the line. */
export function pasteFailureLine(error: unknown): string {
  logFailure("paste", error);
  return `The item could not be pasted. ${libraryFailureCause(error)}`;
}
