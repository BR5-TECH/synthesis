import { describe, expect, it } from "vitest";

import type { McpConfigError, McpServer } from "../types";
import { CONFIG_ERROR_TEXT, USE_HTTPS_TEXT } from "./mcpServerText";
import shared from "./mcpValidation.cases.json";
import {
  buildRecord,
  cwdStaysInside,
  emptyForm,
  formFromRecord,
  newRow,
  refusalField,
  secretSteps,
  SECRET_LINE_BREAK_TEXT,
  slugify,
  validateForm,
  type McpServerForm,
} from "./mcpValidation";

const NEW = { otherIds: [], isNew: true };

function stdioForm(over: Partial<McpServerForm> = {}): McpServerForm {
  return { ...emptyForm(), name: "Docs", id: "docs", command: "npx", ...over };
}

function httpForm(over: Partial<McpServerForm> = {}): McpServerForm {
  return {
    ...emptyForm(),
    name: "Tracker",
    id: "tracker",
    transport: "http",
    url: "https://mcp.example.com/mcp",
    ...over,
  };
}

describe("MSS-FR-DVDX: the ID slug", () => {
  it("MSS-FR-DVDX: lowercases, joins words with hyphens, and cuts to 32 characters", () => {
    expect(slugify("Issue tracker")).toBe("issue-tracker");
    expect(slugify("  --Docs  Index!! ")).toBe("docs-index");
    expect(slugify("Ünïcode Café")).toBe("unicode-cafe");
    expect(slugify("a".repeat(40))).toHaveLength(32);
    // A cut that ends on a hyphen drops it.
    expect(slugify(`${"a".repeat(31)} b`)).toBe("a".repeat(31));
    expect(slugify("!!!")).toBe("");
  });
});

describe("MSS-FR-BEQD: the field checks of the core", () => {
  // The backend test reads the same rows (`src-tauri/src/mcp/tests/config.rs`).
  it("MSS-FR-BEQD: the shared rows are read", () => {
    expect(shared.cases.length).toBeGreaterThanOrEqual(50);
  });

  it.each(shared.cases)("MSS-FR-BEQD, MSS-FR-OKDG / $name", ({ record, server, transport, error }) => {
    const base = shared.records[record as keyof typeof shared.records];
    const form = formFromRecord({
      ...base,
      ...server,
      transport: { ...base.transport, ...transport },
    } as unknown as McpServer);
    const problems = validateForm(form, NEW);
    if (error === null) {
      expect(problems).toEqual({});
      return;
    }
    // MSS-FR-GHDO: a plain HTTP URL to another computer has its own text.
    const text =
      error === "invalid_url" && form.url.startsWith("http://")
        ? USE_HTTPS_TEXT
        : CONFIG_ERROR_TEXT[error as McpConfigError];
    expect(Object.values(problems)).toEqual([text]);
    // One field, or one row of the list that the backend refuses.
    const place = (field: string | null) => field?.split(":")[0];
    expect(place(Object.keys(problems)[0])).toBe(place(refusalField(error, form)));
  });

  it("MSS-FR-GHDO: the text for a plain HTTP URL to another computer", () => {
    expect(USE_HTTPS_TEXT).toBe("Use https for a server on another computer.");
  });

  it.each(shared.secretValues)(
    "MSS-FR-BEQD / MCS-FR-IXHD: a secret value with a line break ($slot, $value)",
    ({ slot, value, allowed }) => {
      const [list, name] = slot.split(":");
      const row = newRow({ name, value, secret: true });
      const form =
        list === "env"
          ? stdioForm({ env: [row] })
          : list === "header"
            ? httpForm({ headers: [row] })
            : httpForm({ auth: "bearer", bearer: { value, clear: false } });
      const field = list === "bearer" ? "bearer" : `${list}:${row.key}`;
      expect(validateForm(form, NEW)).toEqual(allowed ? {} : { [field]: SECRET_LINE_BREAK_TEXT });
    },
  );

  it("MSS-FR-BEQD / MCS-FR-IXHD: the text for a secret value with a line break", () => {
    expect(SECRET_LINE_BREAK_TEXT).toBe("The value cannot hold a line break.");
  });

  it("MSS-FR-BEQD / MCS-FR-LLQD: the ID is unique on add, and is not checked on edit", () => {
    expect(validateForm(stdioForm(), { otherIds: ["docs"], isNew: true }).id).toBe(
      CONFIG_ERROR_TEXT.duplicate_id,
    );
    // MSS-FR-DVDX: on edit, the ID is fixed and is not checked.
    expect(validateForm(stdioForm({ id: "Bad" }), { otherIds: [], isNew: false }).id).toBeUndefined();
  });

  it("MSS-FR-BEQD / MCS-FR-KLQS: a Windows path that leaves the project is refused, and an empty folder is not", () => {
    expect(cwdStaysInside("C:\\x")).toBe(false);
    expect(cwdStaysInside("a\\..\\..\\x")).toBe(false);
    expect(validateForm(stdioForm({ cwd: "" }), NEW).cwd).toBeUndefined();
  });

  it("MSS-FR-BEQD / MCS-FR-KALQ: the problem of a variable shows under its own row", () => {
    const good = newRow({ name: "API_KEY", value: "x" });
    const bad = newRow({ name: "1KEY", value: "x" });
    const twice = newRow({ name: "API_KEY", secret: true });
    const problems = validateForm(stdioForm({ env: [good, bad, twice] }), NEW);
    expect(problems[`env:${good.key}`]).toBeUndefined();
    expect(problems[`env:${bad.key}`]).toBe(CONFIG_ERROR_TEXT.invalid_env_name);
    expect(problems[`env:${twice.key}`]).toBe(CONFIG_ERROR_TEXT.duplicate_name);
    // A row with no name and no value says nothing.
    expect(validateForm(stdioForm({ env: [newRow()] }), NEW)).toEqual({});
  });

  it("MSS-FR-BEQD / MCS-FR-DINZ: the problem of a header shows under its own row", () => {
    const good = newRow({ name: "X-Team", value: "a" });
    const bad = newRow({ name: "X Team", value: "a" });
    const twice = newRow({ name: "x-team", secret: true });
    const problems = validateForm(httpForm({ headers: [good, bad, twice] }), NEW);
    expect(problems[`header:${good.key}`]).toBeUndefined();
    expect(problems[`header:${bad.key}`]).toBe(CONFIG_ERROR_TEXT.invalid_header_name);
    expect(problems[`header:${twice.key}`]).toBe(CONFIG_ERROR_TEXT.duplicate_name);
  });

  it("MSS-FR-BEQD / MCS-FR-UAAN: a callback port that is no 16-bit number is refused", () => {
    const port = (text: string) =>
      validateForm(httpForm({ auth: "oauth2", callbackPortText: text }), NEW).callbackPort;
    for (const bad of ["65536", "80.5", "abc", "-1"]) {
      expect(port(bad)).toBe(CONFIG_ERROR_TEXT.invalid_callback_port);
    }
  });
});

describe("MSS-FR-BHNZ: the record the dialog saves", () => {
  it("MSS-FR-XMNV / MSS-FR-BHNZ: a local record splits the arguments by line and the rows by Secret", () => {
    const form = stdioForm({
      name: "  Docs  ",
      argsText: "-y\n\ndocs-mcp-server\r\n--flag value",
      cwd: " tools ",
      env: [
        newRow({ name: "MODE", value: "fast" }),
        newRow({ name: "DOCS_API_KEY", value: "s3cret", secret: true }),
        newRow(),
      ],
    });
    const record = buildRecord(form, null);
    expect(record).toEqual({
      id: "docs",
      name: "Docs",
      enabled: true,
      disabledTools: [],
      transport: {
        kind: "stdio",
        command: "npx",
        args: ["-y", "docs-mcp-server", "--flag value"],
        cwd: "tools",
        env: { MODE: "fast" },
        secretEnv: ["DOCS_API_KEY"],
      },
    });
    // No secret value is in the record.
    expect(JSON.stringify(record)).not.toContain("s3cret");
  });

  it("MSS-FR-HIWH: a remote record keeps the OAuth fields for oauth2 alone", () => {
    const oauth = buildRecord(
      httpForm({ auth: "oauth2", clientId: " app ", scopesText: " read  write ", callbackPortText: "8765" }),
      null,
    );
    expect(oauth.transport).toEqual({
      kind: "http",
      url: "https://mcp.example.com/mcp",
      headers: {},
      secretHeaders: [],
      auth: "oauth2",
      clientId: "app",
      scopes: ["read", "write"],
      callbackPort: 8765,
    });
    const bearer = buildRecord(
      httpForm({ auth: "bearer", clientId: "app", scopesText: "read", callbackPortText: "8765" }),
      null,
    );
    expect(bearer.transport).toMatchObject({ auth: "bearer", clientId: null, scopes: [], callbackPort: null });
  });

  it("MSS-FR-MWAV: an edit keeps enabled and disabledTools, and the form round-trips the record", () => {
    const record: McpServer = {
      id: "tracker",
      name: "Tracker",
      enabled: false,
      disabledTools: ["delete_issue"],
      transport: {
        kind: "http",
        url: "https://mcp.example.com/mcp",
        headers: { "X-Team": "platform" },
        secretHeaders: ["X-Api-Key"],
        auth: "oauth2",
        clientId: null,
        scopes: ["issues:read"],
        callbackPort: null,
      },
    };
    const form = formFromRecord(record);
    expect(form.idEdited).toBe(true);
    expect(form.headers.map((r) => [r.name, r.value, r.secret])).toEqual([
      ["X-Team", "platform", false],
      ["X-Api-Key", "", true],
    ]);
    expect(buildRecord(form, record)).toEqual(record);
  });
});

describe("MSS-FR-UWZQ, MSS-FR-IUMU: the secret steps of a save", () => {
  it("MSS-FR-IUMU: a typed value sets, an empty field keeps, a Clear clears a stored value", () => {
    const typed = newRow({ name: "TYPED", value: "v", secret: true });
    const kept = newRow({ name: "KEPT", secret: true });
    const cleared = newRow({ name: "CLEARED", secret: true, clear: true });
    const clearedMissing = newRow({ name: "NONE", secret: true, clear: true });
    const plain = newRow({ name: "PLAIN", value: "p" });
    const steps = secretSteps(stdioForm({ env: [cleared, typed, kept, clearedMissing, plain] }), [
      { slot: "env:TYPED", present: false },
      { slot: "env:KEPT", present: true },
      { slot: "env:CLEARED", present: true },
      { slot: "env:NONE", present: false },
    ]);
    // The typed values first, then the cleared ones.
    expect(steps).toEqual([
      { kind: "set", slot: "env:TYPED", field: `env:${typed.key}`, value: "v" },
      { kind: "clear", slot: "env:CLEARED", field: `env:${cleared.key}`, value: "" },
    ]);
  });

  it("MCS-FR-QBFA: the bearer slot for bearer, the client secret slot with a client ID only", () => {
    const bearer = secretSteps(httpForm({ auth: "bearer", bearer: { value: "tok", clear: false } }), []);
    expect(bearer.map((s) => s.slot)).toEqual(["bearer"]);
    // The bearer field of a form that is not bearer is not a slot of the record.
    expect(secretSteps(httpForm({ auth: "none", bearer: { value: "tok", clear: false } }), [])).toEqual([]);
    const noClient = httpForm({ auth: "oauth2", clientSecret: { value: "cs", clear: false } });
    expect(secretSteps(noClient, [])).toEqual([]);
    const withClient = httpForm({
      auth: "oauth2",
      clientId: "app",
      clientSecret: { value: "cs", clear: false },
      headers: [newRow({ name: "X-Key", value: "k", secret: true })],
    });
    expect(secretSteps(withClient, []).map((s) => [s.slot, s.field])).toEqual([
      ["header:X-Key", `header:${withClient.headers[0].key}`],
      ["oauth_client_secret", "clientSecret"],
    ]);
  });
});

describe("MSS-FR-UWZQ: the field a refusal shows under", () => {
  it("MSS-FR-UWZQ: a code that names a field goes under it; any other goes to the top", () => {
    const env = newRow({ name: "1X", value: "a" });
    const form = stdioForm({ env: [env] });
    expect(refusalField("duplicate_id", form)).toBe("id");
    expect(refusalField("invalid_name", form)).toBe("name");
    expect(refusalField("invalid_command", form)).toBe("command");
    expect(refusalField("invalid_cwd", form)).toBe("cwd");
    expect(refusalField("invalid_env_name", form)).toBe(`env:${env.key}`);
    expect(refusalField("duplicate_name", form)).toBe(`env:${env.key}`);
    expect(refusalField("invalid_url", httpForm())).toBe("url");
    expect(refusalField("invalid_callback_port", httpForm({ auth: "oauth2" }))).toBe("callbackPort");
    expect(refusalField("invalid_header_name", httpForm())).toBeNull();
    expect(refusalField("no_project_open", form)).toBeNull();
    expect(refusalField("malformed_project_config", form)).toBeNull();
  });
});
