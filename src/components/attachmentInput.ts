/**
 * The pure helpers of comment attachments (`CMT-comments.md` CMT-FR-45 …
 * CMT-FR-51): how a picked file becomes the input an append carries, and which
 * addresses and bytes the rail is willing to render.
 */
import { DOCX_MEDIA_TYPE } from "./commentDocuments";
import type { AttachmentInput } from "../types";

/**
 * The media type of a link, guessed from its path.
 *
 * A guess rather than a probe: resolving the address to ask what it serves would
 * be a network request, and CMS-FR-43 records a link without ever fetching it.
 * An extension we do not recognise yields a type the backend refuses
 * (CMS-FR-47), which the card reports — better than inventing `image/png` for a
 * link that turns out to be something else entirely.
 */
export function guessMediaType(pathOrName: string): string {
  const ext = pathOrName.split("?")[0].split("#")[0].split(".").pop()?.toLowerCase() ?? "";
  switch (ext) {
    case "png":
      return "image/png";
    case "jpg":
    case "jpeg":
      return "image/jpeg";
    case "gif":
      return "image/gif";
    case "webp":
      return "image/webp";
    case "svg":
      return "image/svg+xml";
    case "bmp":
      return "image/bmp";
    case "avif":
      return "image/avif";
    case "pdf":
      return "application/pdf";
    case "docx":
      return DOCX_MEDIA_TYPE;
    case "txt":
    case "log":
      return "text/plain";
    case "md":
    case "markdown":
      return "text/markdown";
    default:
      return "application/octet-stream";
  }
}

/**
 * The schemes an attachment's address may be rendered into an `href` or a `src`.
 *
 * The backend refuses anything else at write time (CMS-FR-43), so this is the
 * second line rather than the first — but the first line guards *writes*, and
 * what reaches here is a line out of a log file that is committed to a
 * repository, shared through a merge, and editable by hand. A `javascript:` URL
 * in an `href` is script execution, so the render path checks for itself rather
 * than trusting a value that arrived from disk.
 */
const RENDERABLE_SCHEMES = ["http:", "https:"];

/** The address to render, or `null` when it is not one we will link to. */
export function safeUrl(raw: string): string | null {
  try {
    return RENDERABLE_SCHEMES.includes(new URL(raw).protocol) ? raw : null;
  } catch {
    // Not an absolute URL at all — a relative one has no origin here, and a
    // malformed one is not something to hand to the browser.
    return null;
  }
}

/**
 * A `data:` URL for stored bytes, built only for a media type we are willing to
 * inline.
 *
 * Deliberately narrower than the set the backend accepts: `application/pdf` and
 * `text/plain` are served as a download chip rather than inlined, and anything
 * a crafted line might claim — `text/html` above all — yields nothing at all,
 * because a `data:text/html` URL in an `href` is a page that runs script.
 */
export function inlineDataUrl(mediaType: string, base64: string): string | null {
  const base = mediaType.split(";")[0].trim().toLowerCase();
  // The shape is checked, not just the prefix: `image/png,text/html` starts
  // with `image/` and would otherwise be pasted into the URL verbatim, where
  // the comma ends the type and `text/html` is what the browser would honour.
  // A media type carries exactly one `/` and no separators of its own.
  if (!/^[a-z0-9][a-z0-9!#$&^_.+-]*\/[a-z0-9][a-z0-9!#$&^_.+-]*$/.test(base)) {
    return null;
  }
  // SVG is excluded even though the backend accepts it as an image: an SVG
  // document can carry script, and the thumbnail below is wrapped in an anchor
  // to its own source, so inlining one would put a scriptable document behind a
  // click. It renders as a named chip instead — the picture is lost, the hole
  // is not. A *hosted* SVG is unaffected: that path renders the http(s) address
  // `safeUrl` already vetted, not bytes this application inlined.
  if (base === "image/svg+xml") return null;
  return base.startsWith("image/") ? `data:${base};base64,${base64}` : null;
}

/**
 * A `data:` URL for bytes we will not inline — a PDF, a text file, an SVG.
 *
 * Always `application/octet-stream`, whatever the line claims the type is, so
 * activating the chip saves the file instead of asking the browser to render a
 * document of a type an attacker chose. That is what lets CMT-FR-48's "opens it"
 * hold for a non-image without reintroducing the hole `inlineDataUrl` closes.
 */
export function downloadDataUrl(base64: string): string {
  return `data:application/octet-stream;base64,${base64}`;
}

/** Base64 of a file's bytes, with no `data:` prefix — what CMS-FR-43 expects. */
export function encodeBytes(bytes: Uint8Array): string {
  let binary = "";
  for (let i = 0; i < bytes.length; i += 1) binary += String.fromCharCode(bytes[i]);
  return btoa(binary);
}

/** Turn a picked, pasted, or dropped file into the input an append carries. */
export async function fileToInput(file: File): Promise<AttachmentInput> {
  const buffer = await file.arrayBuffer();
  return {
    kind: "inline",
    // A browser leaves `type` empty for an extension it does not know; falling
    // back to the name keeps a legitimate `.png` from being refused for it.
    // CVP-FR-YBTS: a file that the system names as generic bytes is sent as
    // the type of its extension, for example `.docx` and `.md`.
    mediaType:
      file.type !== "" && file.type !== "application/octet-stream"
        ? file.type
        : guessMediaType(file.name),
    filename: file.name !== "" ? file.name : "attachment",
    data: encodeBytes(new Uint8Array(buffer)),
  };
}
