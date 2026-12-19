/**
 * OAV-FR-QSNO, OAV-FR-GFIU: the transport of "Try it out" in the API view.
 *
 * Swagger UI sends a request with a `fetch`-like function. This one hands the
 * request to `"send an HTTP request"` (`OHR-openapi-http-request.md`), so the
 * request leaves from the backend and not from the webview, and it turns the
 * result back into a `Response`.
 */
import { sendHttpRequest, type HttpRequestErrorPayload } from "../../api";
import { logWarn } from "../../logging";

/** The part of a Swagger UI request this transport reads. */
export interface SwaggerFetchInit {
  method?: string;
  headers?: Record<string, string> | Headers | [string, string][];
  body?: BodyInit | null;
}

/** Statuses whose response has no body (Fetch standard "null body status"). */
const NULL_BODY_STATUSES = new Set([101, 103, 204, 205, 304]);

function toBase64(bytes: Uint8Array): string {
  let binary = "";
  const step = 0x8000;
  for (let i = 0; i < bytes.length; i += step) {
    binary += String.fromCharCode(...bytes.subarray(i, i + step));
  }
  return btoa(binary);
}

function fromBase64(text: string): Uint8Array {
  const binary = atob(text);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
  return bytes;
}

function headerList(headers: SwaggerFetchInit["headers"]): [string, string][] {
  if (!headers) return [];
  if (headers instanceof Headers) return [...headers.entries()];
  if (Array.isArray(headers)) return headers.map(([k, v]) => [k, String(v)]);
  return Object.entries(headers)
    .filter(([, v]) => v !== undefined && v !== null)
    .map(([k, v]) => [k, String(v)]);
}

/**
 * The bytes of the body, and the content type that the body itself gives —
 * the multipart boundary of a form, for example.
 */
async function encodeBody(
  body: BodyInit | null | undefined,
): Promise<{ base64: string | null; contentType: string | null }> {
  if (body === undefined || body === null) return { base64: null, contentType: null };
  const probe = new Response(body);
  const bytes = new Uint8Array(await probe.arrayBuffer());
  return { base64: toBase64(bytes), contentType: probe.headers.get("content-type") };
}

/** The host of the URL, for a log record that holds nothing else of it. */
function hostOf(url: string): string {
  try {
    return new URL(url).host;
  } catch {
    return "";
  }
}

function isRequestError(value: unknown): value is HttpRequestErrorPayload {
  return (
    typeof value === "object" &&
    value !== null &&
    typeof (value as { kind?: unknown }).kind === "string" &&
    typeof (value as { message?: unknown }).message === "string"
  );
}

/**
 * OAV-FR-QSNO: send one Try it out request through the backend. A failure of
 * the backend operation rejects with its message, which Swagger UI shows in
 * the response area (OAV-FR-GFIU).
 */
export async function backendFetch(url: string, init: SwaggerFetchInit = {}): Promise<Response> {
  const method = (init.method ?? "GET").toUpperCase();
  const headers = headerList(init.headers);
  const { base64, contentType } = await encodeBody(init.body);
  if (contentType && !headers.some(([k]) => k.toLowerCase() === "content-type")) {
    headers.push(["content-type", contentType]);
  }
  let result;
  try {
    result = await sendHttpRequest({ method, url, headers, bodyBase64: base64 });
  } catch (error) {
    // OAV-FR-OSAJ: the method, the host, and the kind; never the URL path,
    // the query, a header, or the body.
    const kind = isRequestError(error) ? error.kind : "unknown";
    logWarn(["frontend"], "OpenAPI request failed", { method, host: hostOf(url), kind });
    const message = isRequestError(error)
      ? error.message
      : error instanceof Error
        ? error.message
        : String(error);
    throw new Error(message);
  }
  if (result.status < 200 || result.status > 599) {
    throw new Error(`The server answered with status ${result.status}`);
  }
  const body = NULL_BODY_STATUSES.has(result.status)
    ? null
    : (fromBase64(result.bodyBase64) as Uint8Array<ArrayBuffer>);
  const responseHeaders = new Headers();
  for (const [name, value] of result.headers) {
    try {
      responseHeaders.append(name, value);
    } catch {
      // A header that the Fetch API refuses is left out of the view.
    }
  }
  const response = new Response(body, {
    status: result.status,
    statusText: result.statusText,
    headers: responseHeaders,
  });
  // Swagger UI shows the URL of the response; a built `Response` has none.
  Object.defineProperty(response, "url", { value: result.url });
  return response;
}

/**
 * OAV-FR-TAPV, OAV-FR-QSNO: the fetch of the Swagger UI resolver. The API view
 * reads no file and no URL to resolve a `$ref` to another document.
 */
export function refuseFetch(): Promise<never> {
  return Promise.reject(
    new Error("The API view does not read other documents. The reference is not resolved."),
  );
}
