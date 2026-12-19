/**
 * OAV-FR-WQUB, OAV-FR-MIDK, OAV-FR-QSNO, OAV-FR-TAPV: Swagger UI over one
 * OpenAPI document. This module is loaded only when an API view first shows
 * (OAV-FR-UQCP), so the Swagger UI code and styles stay out of the start of the
 * application.
 */
import SwaggerUI from "swagger-ui-react";
import swaggerCss from "swagger-ui-react/swagger-ui.css?inline";

import { backendFetch, refuseFetch } from "./openApiTransport";
import { injectSwaggerCss } from "./swaggerTheme";

// OAV-FR-XFLC: the Swagger UI styles, with its dark theme tied to the theme of
// the application.
injectSwaggerCss(swaggerCss);

/** A Swagger UI request, as `executeRequest` receives it. */
type ExecuteRequest = Record<string, unknown>;

/**
 * OAV-FR-QSNO: each Try it out request goes through the backend. Swagger UI
 * hands its `fn.fetch` to Execute as well, so that function stays as it is;
 * `guardRequest` sends the other requests the same way and refuses the read
 * of another document.
 */
const synthesisTransport = () => ({
  statePlugins: {
    spec: {
      wrapActions: {
        executeRequest:
          (original: (req: ExecuteRequest) => unknown) => (req: ExecuteRequest) =>
            original({ ...req, userFetch: backendFetch }),
      },
    },
  },
});

const PLUGINS = [synthesisTransport];

/** A request as the Swagger UI client hands it to its request interceptor. */
type InterceptedRequest = { userFetch?: unknown; loadSpec?: unknown } & Record<string, unknown>;

/**
 * OAV-FR-QSNO, OAV-FR-TAPV: every request of Swagger UI passes here just
 * before it is sent. The read of a document — the read of another document
 * for a `$ref` — is refused. Every other request, a Try it out request or a
 * token request of the Authorize dialog, goes through the backend. So nothing
 * leaves the webview.
 */
export function guardRequest(request: InterceptedRequest): InterceptedRequest {
  request.userFetch = request.loadSpec ? refuseFetch : backendFetch;
  return request;
}

export default function OpenApiSwagger({ spec }: { spec: Record<string, unknown> }) {
  return (
    <div className="openapi-view__swagger" data-testid="openapi-swagger">
      <SwaggerUI
        spec={spec}
        plugins={PLUGINS}
        requestInterceptor={guardRequest}
        docExpansion="list"
        deepLinking={false}
        defaultModelsExpandDepth={1}
        queryConfigEnabled={false}
      />
    </div>
  );
}
