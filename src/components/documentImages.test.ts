/** The image hosts of the document surfaces (`DIM-document-images.md`). */
import { beforeEach, expect, it, vi } from "vitest";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invokeMock(...args) }));

import { editorImageHost, readerImageHost } from "./documentImages";

const PNG = "data:image/png;base64,iVBORw0KGgo=";
const WEB = "https://example.com/x.png";
const SVG = "data:image/svg+xml;base64,PHN2Zz4=";

beforeEach(() => {
  invokeMock.mockReset();
  invokeMock.mockImplementation(async (cmd: string, args: Record<string, unknown>) => {
    if (cmd !== "read_document_image") throw new Error(`unexpected ${cmd}`);
    if (args.destination !== "img/a.png") throw "image_not_found";
    return { mediaType: "image/png", data: "QUJD" };
  });
});

const FILE = "data:image/png;base64,QUJD";

it.each([
  // DTV-FR-SPUB, SDV-FR-JNYV: bytes of a raster type, and files of the project.
  ["reader", PNG, PNG],
  ["reader", `  ${PNG}  `, PNG],
  ["reader", "DATA:IMAGE/JPEG;base64,AA==", "DATA:IMAGE/JPEG;base64,AA=="],
  ["reader", "img/a.png", FILE],
  ["reader", "img/none.png", null],
  ["reader", WEB, null],
  ["reader", "//example.com/x.png", null],
  ["reader", "file:///etc/passwd", null],
  ["reader", "/etc/passwd", null],
  ["reader", SVG, null],
  ["reader", "data:text/html;base64,PHNjcmlwdD4=", null],
  // EDT-FR-OFQM: the Editor draws a web address and a data URI as they stand.
  ["editor", "img/a.png", FILE],
  ["editor", "img/none.png", null],
  ["editor", WEB, WEB],
  ["editor", SVG, SVG],
])("DTV-FR-SPUB, SDV-FR-JNYV, EDT-FR-OFQM: the %s gives %s as %s", async (host, destination, expected) => {
  const of = host === "reader" ? readerImageHost("docs/guide.md") : editorImageHost("docs/guide.md");
  await expect(of.resolve(destination)).resolves.toBe(expected);
  const asked = destination.startsWith("img/")
    ? [["read_document_image", { document: "docs/guide.md", destination }]]
    : [];
  expect(invokeMock.mock.calls).toEqual(asked);
});
