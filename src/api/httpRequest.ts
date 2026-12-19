/**
 * `"send an HTTP request"` (`OHR-openapi-http-request.md` OHR-FR-WNXA): the
 * backend sends one request for the API view of an OpenAPI file.
 */
import { invoke } from "./invoke";

/** The `HttpRequest` payload of OHR. */
export interface HttpRequestPayload {
  method: string;
  url: string;
  headers: [string, string][];
  bodyBase64: string | null;
}

/** The `HttpResponse` payload of OHR. */
export interface HttpResponsePayload {
  status: number;
  statusText: string;
  url: string;
  headers: [string, string][];
  bodyBase64: string;
  truncated: boolean;
}

/** The `HttpRequestError` payload of OHR. */
export interface HttpRequestErrorPayload {
  kind: "invalid_request" | "timeout" | "network";
  message: string;
}

export const sendHttpRequest = (request: HttpRequestPayload) =>
  invoke<HttpResponsePayload>("send_http_request", { request });
