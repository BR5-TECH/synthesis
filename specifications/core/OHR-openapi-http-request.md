# OpenAPI HTTP request

**Spec code:** `OHR`

## Intent
The API view of an OpenAPI file (`../ui/OAV-openapi-view.md`) lets the author send a request to the API that the document describes, and get a token for it in the Authorize dialog. A request from the webview to another origin fails the CORS check of most APIs, so the backend sends the request for the view and returns the response as the server gave it. The operation sends one request and keeps nothing: no cookie, no connection state that the author can see, and no record of the request content. Out of scope: proxies that the author configures, client certificates, streaming responses, and WebSocket connections.

## Functional requirements
1. **OHR-FR-WNXA** `"send an HTTP request"` exists as a Tauri command with the payload shapes of the contract surface.
2. **OHR-FR-DHRK** The command sends one request with the given method, URL, headers, and body, and returns the status, the status text, the response headers, and the response body of the final response.
3. **OHR-FR-QZEB** The command accepts only an absolute URL with the scheme `http` or `https`. Any other URL returns the error `invalid_request` and sends nothing.
4. **OHR-FR-LSMC** The command accepts only the methods `GET`, `POST`, `PUT`, `PATCH`, `DELETE`, `HEAD`, `OPTIONS`, and `TRACE`. Any other method, a header name or value that is not valid, or a body that is not valid base64 returns the error `invalid_request` and sends nothing.
5. **OHR-FR-TJVU** A response with any status, 400 and above included, is a result and not an error.
6. **OHR-FR-NKEO** The command follows at most 10 redirects. A response after 10 redirects returns the error `network`.
7. **OHR-FR-FPBA** A request that has no complete response after 30 seconds returns the error `timeout`.
8. **OHR-FR-HYIG** The command reads at most 10 MiB of the response body. When the body is longer, the result holds the first 10 MiB and `truncated` is true.
9. **OHR-FR-XCWD** A failure to connect, a TLS failure, or a failure while the body is read returns the error `network` with the reason.
10. **OHR-FR-ZOMP** The command keeps no cookie and no other state from one call to the next. It reads no project file and writes nothing to disk.
11. **OHR-FR-BUGE** Each call logs one record under the `backend` domain through `src-tauri/src/logging.rs`: `INFO` with the method, the host, the status, and the duration on a result, and `WARN` with the method, the host, and the error kind on an error. No record holds the path, the query, a header, or a body.
    - *Why:* the URL, the headers, and the body can hold credentials, and nothing downstream redacts a log record.

## Contract surface

### Tauri commands
- `"send an HTTP request"` → `send_http_request(request: HttpRequest)` → `HttpResponse`, or `HttpRequestError` as the error.

### Payload shapes
```
HttpRequest {
  method,       // "GET" | "POST" | "PUT" | "PATCH" | "DELETE" | "HEAD" | "OPTIONS" | "TRACE"
  url,          // absolute http or https URL
  headers,      // [[name, value]] in the order the client gives them
  bodyBase64    // the request body bytes as base64, or null for no body
}

HttpResponse {
  status,       // number, e.g. 200
  statusText,   // the canonical reason phrase of the status, or ""
  url,          // the URL of the final response, after redirects
  headers,      // [[name, value]] in the order the server sent them
  bodyBase64,   // the response body bytes as base64
  truncated     // true when the body was longer than 10 MiB
}

HttpRequestError {
  kind,         // "invalid_request" | "timeout" | "network"
  message       // a statement of the reason, without a header or a body
}
```

## Non-functional requirements
- The command uses the TLS roots that the application already uses for its other HTTPS calls.
- The command runs on the async runtime and does not block the main thread.
- The command answers the same whether or not a project is open.
