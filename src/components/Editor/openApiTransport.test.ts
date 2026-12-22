// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

import * as logging from "../../logging";
import { resetLogBufferForTest } from "../../logging";
import { backendFetch, refuseFetch } from "./openApiTransport";
import { injectSwaggerCss, scopeSwaggerCss } from "./swaggerTheme";

const b64 = (text: string) => btoa(text);
const unb64 = (text: string) => atob(text);

interface Sent {
  method: string;
  url: string;
  headers: [string, string][];
  bodyBase64: string | null;
}

function answer(result: unknown, failure?: unknown): { sent: Sent[] } {
  const record = { sent: [] as Sent[] };
  invokeMock.mockImplementation(async (cmd: string, args: unknown) => {
    if (cmd === "append_log_records") return undefined;
    if (cmd === "send_http_request") {
      record.sent.push((args as { request: Sent }).request);
      if (failure !== undefined) return Promise.reject(failure);
      return result;
    }
    return Promise.reject(new Error(`unexpected invoke ${cmd}`));
  });
  return record;
}

const OK = {
  status: 200,
  statusText: "OK",
  url: "https://api.example.com/v1/pets?limit=2",
  headers: [
    ["content-type", "application/json"],
    ["x-trace", "abc"],
  ],
  bodyBase64: b64('{"id":7}'),
  truncated: false,
};

beforeEach(() => {
  invokeMock.mockReset();
  resetLogBufferForTest();
});

afterEach(() => vi.restoreAllMocks());

describe("the Try it out transport", () => {
  it("OAV-FR-QSNO, OAV-FR-MIDK: a request goes to send_http_request and its result becomes the response", async () => {
    const { sent } = answer(OK);
    const res = await backendFetch("https://api.example.com/v1/pets?limit=2", {
      method: "post",
      headers: { "content-type": "application/json", "x-api-key": "k" },
      body: '{"name":"rex"}',
    });
    expect(sent).toHaveLength(1);
    expect(sent[0].method).toBe("POST");
    expect(sent[0].url).toBe("https://api.example.com/v1/pets?limit=2");
    expect(sent[0].headers).toEqual([
      ["content-type", "application/json"],
      ["x-api-key", "k"],
    ]);
    expect(unb64(sent[0].bodyBase64!)).toBe('{"name":"rex"}');

    expect(res.status).toBe(200);
    expect(res.statusText).toBe("OK");
    expect(res.url).toBe(OK.url);
    expect(res.headers.get("x-trace")).toBe("abc");
    expect(await res.json()).toEqual({ id: 7 });
  });

  it("OAV-FR-QSNO: a request without a body sends a null body and the GET method by default", async () => {
    const { sent } = answer(OK);
    await backendFetch("https://api.example.com/v1/pets");
    expect(sent[0].method).toBe("GET");
    expect(sent[0].bodyBase64).toBeNull();
    expect(sent[0].headers).toEqual([]);
  });

  it("OAV-FR-QSNO: a form body is sent as multipart bytes with its boundary", async () => {
    const { sent } = answer(OK);
    // jsdom replaces the global FormData, and the Response of Node does not
    // read a jsdom form. A form from the Response of Node is the form that the
    // webview gives in the application.
    const form = await new Response("", {
      headers: { "content-type": "application/x-www-form-urlencoded" },
    }).formData();
    form.append("name", "rex");
    await backendFetch("https://api.example.com/v1/pets", { method: "POST", body: form });
    const contentType = sent[0].headers.find(([k]) => k === "content-type")?.[1] ?? "";
    expect(contentType).toMatch(/^multipart\/form-data; boundary=/);
    const body = unb64(sent[0].bodyBase64!);
    expect(body).toContain('name="name"');
    expect(body).toContain("rex");
  });

  it("OAV-FR-QSNO: binary bytes reach the backend unchanged", async () => {
    const { sent } = answer(OK);
    const bytes = new Uint8Array([0, 1, 2, 250, 255]);
    await backendFetch("https://api.example.com/upload", {
      method: "PUT",
      headers: { "content-type": "application/octet-stream" },
      body: bytes,
    });
    const back = Uint8Array.from(unb64(sent[0].bodyBase64!), (c) => c.charCodeAt(0));
    expect([...back]).toEqual([0, 1, 2, 250, 255]);
  });

  it("OAV-FR-QSNO: headers given as Headers or as pairs are sent, and empty values are left out", async () => {
    const { sent } = answer(OK);
    await backendFetch("https://api.example.com/a", { headers: new Headers({ "x-a": "1" }) });
    await backendFetch("https://api.example.com/b", { headers: [["x-b", "2"]] });
    await backendFetch("https://api.example.com/c", {
      headers: { "x-c": "3", "x-none": undefined as unknown as string },
    });
    expect(sent[0].headers).toEqual([["x-a", "1"]]);
    expect(sent[1].headers).toEqual([["x-b", "2"]]);
    expect(sent[2].headers).toEqual([["x-c", "3"]]);
  });

  it("OAV-FR-QSNO: a body larger than one encoding step is sent whole", async () => {
    const { sent } = answer(OK);
    const big = "x".repeat(100_000);
    await backendFetch("https://api.example.com/big", { method: "POST", body: big });
    expect(unb64(sent[0].bodyBase64!)).toBe(big);
  });

  it("OAV-FR-GFIU: a header that the Fetch API refuses is left out, and the response still shows", async () => {
    answer({ ...OK, headers: [["bad header", "x"], ["x-ok", "1"]] });
    const res = await backendFetch("https://api.example.com/x");
    expect(res.headers.get("x-ok")).toBe("1");
  });

  it("OAV-FR-GFIU: a status that a Response cannot hold rejects with a statement", async () => {
    answer({ ...OK, status: 600, statusText: "" });
    await expect(backendFetch("https://api.example.com/x")).rejects.toThrow(/status 600/);
  });

  it("OAV-FR-GFIU, OAV-FR-OSAJ: a rejection that is not an operation error logs the kind unknown", async () => {
    const warn = vi.spyOn(logging, "logWarn");
    answer(undefined, "boom");
    await expect(backendFetch("not a url")).rejects.toThrow("boom");
    expect(warn).toHaveBeenCalledWith(["frontend"], "OpenAPI request failed", {
      method: "GET",
      host: "",
      kind: "unknown",
    });
  });

  it("OAV-FR-GFIU: a status of 400 or more is a response, not an error", async () => {
    answer({ ...OK, status: 404, statusText: "Not Found", bodyBase64: b64("missing") });
    const res = await backendFetch("https://api.example.com/x");
    expect(res.status).toBe(404);
    expect(res.ok).toBe(false);
    expect(await res.text()).toBe("missing");
  });

  it("OAV-FR-GFIU: a 204 response has no body", async () => {
    answer({ ...OK, status: 204, statusText: "No Content", bodyBase64: "" });
    const res = await backendFetch("https://api.example.com/x", { method: "DELETE" });
    expect(res.status).toBe(204);
    expect(await res.text()).toBe("");
  });

  it("OAV-FR-GFIU, OAV-FR-OSAJ: an error of the backend rejects with its message and logs no request content", async () => {
    const warn = vi.spyOn(logging, "logWarn");
    answer(undefined, { kind: "timeout", message: "operation timed out" });
    await expect(
      backendFetch("https://api.example.com/v1/users?token=s3cret", {
        method: "GET",
        headers: { authorization: "Bearer s3cret" },
      }),
    ).rejects.toThrow("operation timed out");
    expect(warn).toHaveBeenCalledWith(["frontend"], "OpenAPI request failed", {
      method: "GET",
      host: "api.example.com",
      kind: "timeout",
    });
    expect(JSON.stringify(warn.mock.calls)).not.toContain("s3cret");
    expect(JSON.stringify(warn.mock.calls)).not.toContain("/v1/users");
  });

  it("OAV-FR-GFIU: an invalid_request error, as for a relative server URL, rejects with its message", async () => {
    answer(undefined, { kind: "invalid_request", message: "the URL must use the http or https scheme" });
    await expect(backendFetch("tauri://localhost/v1/pets")).rejects.toThrow(
      "the URL must use the http or https scheme",
    );
  });

  it("OAV-FR-TAPV: the resolver fetch refuses and sends nothing", async () => {
    answer(OK);
    await expect(refuseFetch()).rejects.toThrow(/not resolved/);
    expect(invokeMock).not.toHaveBeenCalledWith("send_http_request", expect.anything());
  });
});

describe("the theme of the API view", () => {
  it("OAV-FR-XFLC: the dark rules of Swagger UI follow data-theme and paint no html", () => {
    const css =
      "html.dark-mode{background:#1c2022;color-scheme:dark}" +
      "html.dark-mode .swagger-ui{background:#1c2022;color:#e4e6e6}" +
      ".sui\\:text-x:where(.dark-mode,.dark-mode *){color:#fff}" +
      ".swagger-ui .topbar .dark-mode-toggle{cursor:pointer}";
    const out = scopeSwaggerCss(css);
    expect(out).not.toContain("html.dark-mode");
    expect(out).not.toContain("color-scheme:dark");
    expect(out).toContain('[data-theme="dark"] .swagger-ui{background:#1c2022');
    expect(out).toContain(':where([data-theme="dark"] *){color:#fff}');
    expect(out).toContain(".dark-mode-toggle{cursor:pointer}");
  });

  it("OAV-FR-XFLC: no dark rule of the installed stylesheet keeps the class form", () => {
    const css = readFileSync(
      resolve(__dirname, "../../../node_modules/swagger-ui-react/swagger-ui.css"),
      "utf8",
    );
    const out = scopeSwaggerCss(css);
    expect(out).not.toMatch(/html\.dark-mode/);
    expect(out).not.toMatch(/:where\(\.dark-mode/);
    expect(out).toContain('[data-theme="dark"] .swagger-ui');
  });

  it("OAV-FR-XFLC: the stylesheet is added to the document once", () => {
    injectSwaggerCss("html.dark-mode .swagger-ui{color:red}");
    injectSwaggerCss("html.dark-mode .swagger-ui{color:blue}");
    const styles = document.querySelectorAll("style[data-openapi-swagger]");
    expect(styles).toHaveLength(1);
    expect(styles[0].textContent).toContain('[data-theme="dark"] .swagger-ui');
  });
});
