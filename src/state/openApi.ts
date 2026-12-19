/**
 * OAV-FR-KDWT, OAV-FR-RXHN: whether a file is an OpenAPI file, and the read of
 * its buffer for the API view (`OAV-openapi-view.md`).
 *
 * The read is pure and client-side: it parses the buffer the Editor already
 * holds, and it reads no file and no URL.
 */
import { parseDocument } from "yaml";

import { finalExtension } from "./syntaxHighlight";

/** OAV-FR-KDWT: the extensions an OpenAPI file can have. */
const OPENAPI_EXTENSIONS = new Set(["json", "yaml", "yml"]);

/** The read of a buffer for the API view. */
export type OpenApiRead =
  /** The buffer is an OpenAPI document. */
  | { state: "openapi"; spec: Record<string, unknown> }
  /** The buffer reads as JSON or YAML, but it is not an OpenAPI document. */
  | { state: "other" }
  /** OAV-FR-HFQO: the buffer does not read as JSON or YAML. */
  | { state: "error"; message: string; line?: number };

/**
 * OAV-FR-KDWT, OAV-FR-RXHN: the name can hold an OpenAPI document. A Markdown
 * file never can, because its extension is not one of the three.
 */
export function mayBeOpenApiFile(name: string): boolean {
  const ext = finalExtension(name);
  return ext !== null && OPENAPI_EXTENSIONS.has(ext);
}

/** OAV-FR-KDWT: the value is an OpenAPI 3.x or Swagger 2.0 document. */
export function isOpenApiDocument(value: unknown): value is Record<string, unknown> {
  if (value === null || typeof value !== "object" || Array.isArray(value)) return false;
  const doc = value as Record<string, unknown>;
  if (typeof doc.openapi === "string" && doc.openapi.startsWith("3.")) return true;
  return doc.swagger === "2.0";
}

/**
 * The 1-based line of a character offset in the text. An offset at the end of
 * the text, as a parser gives for a structure that is not closed, names the
 * last line that holds text.
 */
function lineAt(text: string, offset: number): number {
  const end = text.trimEnd().length;
  const at = Math.min(offset, Math.max(end - 1, 0));
  let line = 1;
  for (let i = 0; i < at; i++) {
    if (text.charCodeAt(i) === 10) line++;
  }
  return line;
}

/**
 * The line of a `JSON.parse` error, when the engine gives one. V8 states
 * "line N column M" or "position N"; WebKit states neither.
 */
function jsonErrorLine(text: string, message: string): number | undefined {
  const line = /line (\d+) column \d+/.exec(message);
  if (line) return Number(line[1]);
  const position = /position (\d+)/.exec(message);
  if (position) return lineAt(text, Number(position[1]));
  return undefined;
}

function readJson(text: string): OpenApiRead {
  let value: unknown;
  try {
    value = JSON.parse(text);
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    return { state: "error", message, line: jsonErrorLine(text, message) };
  }
  return isOpenApiDocument(value) ? { state: "openapi", spec: value } : { state: "other" };
}

function readYaml(text: string): OpenApiRead {
  const doc = parseDocument(text, { prettyErrors: false });
  const error = doc.errors[0];
  if (error) {
    const line = error.pos?.[0] !== undefined ? lineAt(text, error.pos[0]) : undefined;
    return { state: "error", message: error.message, line };
  }
  let value: unknown;
  try {
    value = doc.toJS({ maxAliasCount: 100 });
  } catch (e) {
    return { state: "error", message: e instanceof Error ? e.message : String(e) };
  }
  return isOpenApiDocument(value) ? { state: "openapi", spec: value } : { state: "other" };
}

/**
 * OAV-FR-KDWT, OAV-FR-HFQO: read the buffer of a file whose name can hold an
 * OpenAPI document. An empty buffer, or one of white space alone, is not an
 * OpenAPI document.
 */
export function readOpenApi(name: string, text: string): OpenApiRead {
  if (!mayBeOpenApiFile(name) || text.trim() === "") return { state: "other" };
  return finalExtension(name) === "json" ? readJson(text) : readYaml(text);
}
