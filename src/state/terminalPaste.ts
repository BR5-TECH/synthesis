/**
 * The native paste into a terminal tab (`../../specifications/ui/TRM-terminals.md`
 * TRM-FR-DHEM, TRM-FR-AJNK).
 *
 * Text goes to `term.paste`, which uses bracketed paste where the session
 * turned it on. An image with no text goes to a file through the backend, and
 * the terminal pastes the path of that file: Claude Code attaches an image
 * when a path to an image file is pasted.
 */
import type { Terminal } from "ghostty-web";
import * as api from "../api";
import { logInfo, logWarn } from "../logging";
import { showToast } from "./toasts";
import { errorCode, findTerminal } from "./terminals";

/** TRM-FR-AJNK: the image of a clipboard, where it holds one. */
function clipboardImage(data: DataTransfer | null | undefined): File | null {
  const items = data?.items;
  if (!items) return null;
  for (let at = 0; at < items.length; at++) {
    const item = items[at];
    if (item.kind === "file" && item.type.startsWith("image/")) return item.getAsFile();
  }
  return null;
}

/** The bytes of a file in standard base64. */
async function base64Of(file: Blob): Promise<string> {
  const bytes = new Uint8Array(await file.arrayBuffer());
  let binary = "";
  const step = 0x8000;
  for (let at = 0; at < bytes.length; at += step) {
    binary += String.fromCharCode(...bytes.subarray(at, at + step));
  }
  return btoa(binary);
}

const NOT_ON_HOST = "Image paste works only in a host terminal.";
const NOT_PASTED = "The image could not be pasted.";

/** TRM-FR-AJNK: the toast of an image paste that pasted nothing. */
function refuse(terminalId: string, level: "Info" | "Error", title: string): void {
  showToast({ key: `terminal-image-paste:${terminalId}`, level, title, body: "", address: null }, { priority: true });
}

/**
 * TRM-FR-AJNK: saves the image and pastes its path into the terminal that
 * `term` gives at that time. A session that is not on the host saves nothing.
 */
export async function pasteImage(
  terminalId: string,
  image: File,
  term: () => Pick<Terminal, "paste"> | null,
): Promise<boolean> {
  if (findTerminal(terminalId)?.runsIn !== "host") {
    logInfo(["frontend"], "terminal image paste refused", { terminalId, code: "image_paste_unsupported" });
    refuse(terminalId, "Info", NOT_ON_HOST);
    return false;
  }
  try {
    const path = await api.saveTerminalPasteImage(terminalId, image.type, await base64Of(image));
    const target = term();
    if (!target) {
      logInfo(["frontend"], "terminal image paste dropped", { terminalId, cause: "terminal_gone" });
      return false;
    }
    target.paste(path);
    logInfo(["frontend"], "terminal image pasted", { terminalId, bytes: image.size });
    return true;
  } catch (err) {
    const code = errorCode(err);
    logWarn(["frontend"], "terminal image paste failed", { terminalId, code });
    if (code === "image_paste_unsupported") refuse(terminalId, "Info", NOT_ON_HOST);
    else refuse(terminalId, "Error", NOT_PASTED);
    return false;
  }
}

/**
 * TRM-FR-DHEM, TRM-FR-AJNK: a native paste into the terminal. It stops the
 * event, so the library's own paste handlers, one of which sends the text
 * raw, do not run. Text wins over an image. Returns whether it pasted text.
 */
export function pasteIntoTerminal(
  event: ClipboardEvent,
  term: Pick<Terminal, "paste"> | null,
  terminalId: string | null = null,
  current: () => Pick<Terminal, "paste"> | null = () => term,
): boolean {
  event.preventDefault();
  event.stopImmediatePropagation();
  if (!term) return false;
  const text = event.clipboardData?.getData("text/plain");
  if (text) {
    term.paste(text);
    return true;
  }
  const image = terminalId === null ? null : clipboardImage(event.clipboardData);
  if (image && terminalId !== null) void pasteImage(terminalId, image, current);
  return false;
}
