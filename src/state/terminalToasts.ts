/**
 * The toasts of the Terminals panel for an action of the author that failed
 * (`NTF-notifications.md` NTF-FR-TSRL, `TRM-terminals.md` TRM-FR-OCSN,
 * TRM-FR-AHXU).
 */
import { showToast } from "./toasts";

/** NTF-FR-TSRL: the key of the toast a failed close shows. */
export const TERMINAL_CLOSE_FAILED_KEY = "terminal-close-failed";
/** NTF-FR-TSRL: the key of the toast a failed pin or unpin shows. */
export const TERMINAL_PIN_FAILED_KEY = "terminal-pin-failed";

/** NTF-FR-TSRL: an Error toast for `count` sessions that did not close. */
export function showTerminalCloseFailed(count: number): void {
  showToast(
    {
      key: TERMINAL_CLOSE_FAILED_KEY,
      level: "Error",
      title: count === 1 ? "Terminal not closed" : "Terminals not closed",
      body:
        count === 1
          ? "The terminal could not be closed."
          : `${count} terminals could not be closed.`,
      address: null,
    },
    { priority: true },
  );
}

/** NTF-FR-TSRL: an Error toast for a pin (`pin` true) or an unpin that failed. */
export function showTerminalPinFailed(pin: boolean): void {
  showToast(
    {
      key: TERMINAL_PIN_FAILED_KEY,
      level: "Error",
      title: pin ? "Terminal not pinned" : "Terminal not unpinned",
      body: pin ? "The terminal could not be pinned." : "The terminal could not be unpinned.",
      address: null,
    },
    { priority: true },
  );
}
