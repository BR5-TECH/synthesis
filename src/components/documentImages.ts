/**
 * The image hosts of the surfaces that show a document of the project
 * (`../../specifications/core/DIM-document-images.md`): the Editor tab
 * (EDT-FR-OFQM), the Document tab (DTV-FR-SPUB), and the report view
 * (SDV-FR-JNYV). Each reads a relative destination through
 * `read_document_image`. Only the Editor draws a web address.
 */
import * as api from "../api";
import type { EditorImageHost } from "./hostImages";

/** A `data:` URI of a raster image type (DTV-FR-SPUB). */
const RASTER_DATA_URI = /^data:image\/(png|jpe?g|gif|webp|bmp|avif)[;,]/i;

/** A destination with a scheme, or one that names a host or the root of a disk. */
const NOT_RELATIVE = /^([a-z][a-z0-9+.-]*:|\/|\\)/i;

/** The image file that a relative destination names, or `null`. */
async function projectImage(document: string | null, destination: string): Promise<string | null> {
  try {
    const image = await api.readDocumentImage(document, destination);
    return `data:${image.mediaType};base64,${image.data}`;
  } catch {
    // The backend logs the code. The surface shows the labelled placeholder.
    return null;
  }
}

/**
 * The host of a read-only surface. A web address shows the placeholder, and
 * nothing is requested for it. `document` is null for a report, whose paths are
 * relative to the project root.
 */
export function readerImageHost(document: string | null): EditorImageHost {
  return {
    resolve: async (destination) => {
      const wanted = destination.trim();
      if (RASTER_DATA_URI.test(wanted)) return wanted;
      return NOT_RELATIVE.test(wanted) ? null : projectImage(document, wanted);
    },
  };
}

/** EDT-FR-OFQM: the host of an Editor on the project file `path`. */
export function editorImageHost(path: string): EditorImageHost {
  return {
    resolve: async (destination) =>
      /^(https?|data):/i.test(destination.trim()) ? destination : projectImage(path, destination),
  };
}
