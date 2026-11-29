/**
 * SNV-FR-OBPP: a keyboard shortcut hint in the form of the platform.
 *
 * macOS shows the key glyphs (⌘K, ⌥↑). Windows and Linux show the key names
 * with a plus (Ctrl+K, Alt+↑). The handlers of these shortcuts read the same
 * modifier that the hint names.
 */
import { isMacPlatform } from "./platform";

/** The hint for the platform's command modifier with `key`: ⌘K or Ctrl+K. */
export function commandHint(key: string, mac: boolean = isMacPlatform()): string {
  return mac ? `⌘${key}` : `Ctrl+${key}`;
}

/** The hint for Option (macOS) or Alt with `key`: ⌥↑ or Alt+↑. */
export function altHint(key: string, mac: boolean = isMacPlatform()): string {
  return mac ? `⌥${key}` : `Alt+${key}`;
}
