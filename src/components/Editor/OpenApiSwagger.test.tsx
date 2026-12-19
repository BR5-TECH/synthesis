/**
 * The real Swagger UI in jsdom: these tests prove that Swagger UI takes the
 * transport of the API view, and not only that the code hands it over.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  cleanup,
  configure,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

import OpenApiSwagger, { guardRequest } from "./OpenApiSwagger";
import { backendFetch, refuseFetch } from "./openApiTransport";
import { resetLogBufferForTest } from "../../logging";

const SPEC = {
  openapi: "3.0.3",
  info: { title: "Pet API", version: "1" },
  servers: [{ url: "https://api.example.com/v1" }],
  paths: {
    "/pets": {
      get: {
        operationId: "listPets",
        summary: "List the pets",
        responses: { "200": { description: "ok" } },
      },
    },
  },
};

// The real Swagger UI is the slowest render of the suite. Each wait of this
// file has 10 s, so a slow runner does not fail it.
configure({ asyncUtilTimeout: 10_000 });

/** What `send_http_request` answers: a result, or an error to reject with. */
let reply: { result?: unknown; error?: unknown } = {};

const fetchSpy = vi.fn(() => Promise.reject(new Error("the webview fetch was called")));

beforeEach(() => {
  invokeMock.mockReset();
  fetchSpy.mockClear();
  resetLogBufferForTest();
  reply = {};
  vi.stubGlobal("fetch", fetchSpy);
  invokeMock.mockImplementation(async (cmd: string) => {
    if (cmd === "append_log_records") return undefined;
    if (cmd === "send_http_request") {
      if (reply.error !== undefined) return Promise.reject(reply.error);
      if (reply.result !== undefined) return reply.result;
      return {
        status: 200,
        statusText: "OK",
        url: "https://api.example.com/v1/pets",
        headers: [["content-type", "application/json"]],
        bodyBase64: btoa('[{"name":"rex"}]'),
        truncated: false,
      };
    }
    return Promise.reject(new Error(`unexpected invoke ${cmd}`));
  });
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

describe("Swagger UI in the API view", () => {
  it(
    "OAV-FR-WQUB, OAV-FR-MIDK, OAV-FR-QSNO: Execute sends the request through the backend and shows the response",
    async () => {
      const { container } = render(<OpenApiSwagger spec={SPEC} />);
      expect(await screen.findByText("Pet API", { exact: false })).toBeInTheDocument();
      // OAV-FR-WQUB: the operation starts collapsed.
      const summary = await waitFor(() => {
        const el = container.querySelector(".opblock-summary-control");
        expect(el).not.toBeNull();
        return el as HTMLElement;
      });
      expect(container.querySelector(".opblock.is-open")).toBeNull();
      fireEvent.click(summary);
      fireEvent.click(await screen.findByRole("button", { name: "Try it out" }));
      fireEvent.click(await screen.findByRole("button", { name: "Execute" }));
      await waitFor(() =>
        expect(invokeMock).toHaveBeenCalledWith("send_http_request", {
          request: expect.objectContaining({
            method: "GET",
            url: "https://api.example.com/v1/pets",
          }),
        }),
      );
      const responses = await waitFor(() => {
        const el = container.querySelector(".live-responses-table");
        expect(el).not.toBeNull();
        return el as HTMLElement;
      });
      await waitFor(() => expect(within(responses).getByText("200")).toBeInTheDocument());
      expect(responses.textContent).toContain("rex");
      expect(responses.textContent).toContain("application/json");
      expect(container.querySelector(".request-url")?.textContent).toContain(
        "https://api.example.com/v1/pets",
      );
      expect(fetchSpy).not.toHaveBeenCalled();
    },
    20_000,
  );

  it(
    "OAV-FR-TAPV, OAV-FR-QSNO: a $ref inside the document resolves, and a $ref to another document is not read",
    async () => {
      const spec = {
        ...SPEC,
        paths: {
          "/pets": {
            get: {
              responses: {
                "200": {
                  description: "ok",
                  content: {
                    "application/json": { schema: { $ref: "#/components/schemas/Pet" } },
                  },
                },
                "404": {
                  description: "gone",
                  content: {
                    "application/json": { schema: { $ref: "https://x.example/pet.yaml#/Pet" } },
                  },
                },
              },
            },
          },
        },
        components: {
          schemas: { Pet: { type: "object", properties: { nickname: { type: "string" } } } },
        },
      };
      const { container } = render(<OpenApiSwagger spec={spec} />);
      expect(await screen.findByText("Pet API", { exact: false })).toBeInTheDocument();
      const summary = await waitFor(() => {
        const el = container.querySelector(".opblock-summary-control");
        expect(el).not.toBeNull();
        return el as HTMLElement;
      });
      fireEvent.click(summary);
      // The internal reference resolves: the example of the response holds
      // the property of the schema.
      await waitFor(() => expect(container.textContent).toContain("nickname"));
      // The external reference is refused, and Swagger UI says so.
      await waitFor(() => expect(container.textContent).toMatch(/not resolved|Could not resolve/));
      expect(fetchSpy).not.toHaveBeenCalled();
      expect(invokeMock).not.toHaveBeenCalledWith("send_http_request", expect.anything());
    },
    20_000,
  );

  it(
    "OAV-FR-GFIU: an error of the backend shows its message in the response area, and a 404 shows as a response",
    async () => {
      reply = { error: { kind: "network", message: "connection refused" } };
      const { container } = render(<OpenApiSwagger spec={SPEC} />);
      const summary = await waitFor(() => {
        const el = container.querySelector(".opblock-summary-control");
        expect(el).not.toBeNull();
        return el as HTMLElement;
      });
      fireEvent.click(summary);
      fireEvent.click(await screen.findByRole("button", { name: "Try it out" }));
      fireEvent.click(await screen.findByRole("button", { name: "Execute" }));
      await waitFor(() =>
        expect(container.querySelector(".responses-wrapper")?.textContent).toContain(
          "connection refused",
        ),
      );

      reply = {
        result: {
          status: 404,
          statusText: "Not Found",
          url: "https://api.example.com/v1/pets",
          headers: [["content-type", "text/plain"]],
          bodyBase64: btoa("no pets"),
          truncated: false,
        },
      };
      fireEvent.click(await screen.findByRole("button", { name: "Execute" }));
      const responses = await waitFor(() => {
        const el = container.querySelector(".live-responses-table");
        expect(el).not.toBeNull();
        expect(el!.textContent).toContain("404");
        return el as HTMLElement;
      });
      expect(responses.textContent).toContain("no pets");
      expect(fetchSpy).not.toHaveBeenCalled();
    },
    20_000,
  );

  it("OAV-FR-QSNO, OAV-FR-TAPV: the guard sends every request through the backend except the read of a document", () => {
    expect(guardRequest({ url: "https://api.example.com/x" }).userFetch).toBe(backendFetch);
    expect(guardRequest({ url: "https://auth.example.com/token", userFetch: fetch }).userFetch).toBe(
      backendFetch,
    );
    expect(guardRequest({ url: "https://x.example/pet.yaml", loadSpec: true }).userFetch).toBe(
      refuseFetch,
    );
  });

  it(
    "OAV-FR-QSNO: the token request of the Authorize dialog goes through the backend",
    async () => {
      const spec = {
        ...SPEC,
        components: {
          securitySchemes: {
            oauth: {
              type: "oauth2",
              flows: {
                clientCredentials: { tokenUrl: "https://auth.example.com/token", scopes: {} },
              },
            },
          },
        },
        security: [{ oauth: [] }],
      };
      render(<OpenApiSwagger spec={spec} />);
      fireEvent.click(await screen.findByRole("button", { name: /Authorize/ }));
      const dialog = await waitFor(() => {
        const el = document.querySelector(".dialog-ux .modal-ux");
        expect(el).not.toBeNull();
        return el as HTMLElement;
      });
      const inputs = dialog.querySelectorAll("input");
      const id = [...inputs].find((i) => i.id.startsWith("client_id"))!;
      const secret = [...inputs].find((i) => i.id.startsWith("client_secret"))!;
      fireEvent.change(id, { target: { value: "app" } });
      fireEvent.change(secret, { target: { value: "s3cret" } });
      const authorize = dialog.querySelector("button.modal-btn.authorize") as HTMLElement;
      expect(authorize).not.toBeNull();
      fireEvent.click(authorize);
      await waitFor(() =>
        expect(invokeMock).toHaveBeenCalledWith("send_http_request", {
          request: expect.objectContaining({
            method: "POST",
            url: "https://auth.example.com/token",
          }),
        }),
      );
      expect(fetchSpy).not.toHaveBeenCalled();
    },
    20_000,
  );
});
