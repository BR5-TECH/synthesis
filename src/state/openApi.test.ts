import { describe, expect, it } from "vitest";

import { isOpenApiDocument, mayBeOpenApiFile, readOpenApi } from "./openApi";

const YAML_3 = "openapi: 3.0.3\ninfo:\n  title: Pets\n  version: '1'\npaths: {}\n";
const YAML_31 = "openapi: '3.1.0'\ninfo: { title: Pets, version: '1' }\npaths: {}\n";
const YAML_2 = "swagger: '2.0'\ninfo: { title: Pets, version: '1' }\npaths: {}\n";
const JSON_3 = JSON.stringify({ openapi: "3.0.0", info: { title: "P", version: "1" }, paths: {} });

describe("OpenAPI detection", () => {
  it("OAV-FR-KDWT: .json, .yaml, and .yml names in any letter case can hold an OpenAPI document", () => {
    for (const name of ["api.json", "api.yaml", "api.yml", "API.YAML", "dir/Spec.Yml", "a.b.JSON"]) {
      expect(mayBeOpenApiFile(name), name).toBe(true);
    }
    for (const name of ["api.md", "api.txt", "api.toml", "openapi", "api.yaml.bak", ".yaml"]) {
      expect(mayBeOpenApiFile(name), name).toBe(false);
    }
  });

  it("OAV-FR-KDWT: OpenAPI 3.0, 3.1, and Swagger 2.0 in YAML are OpenAPI documents", () => {
    for (const text of [YAML_3, YAML_31, YAML_2]) {
      const read = readOpenApi("api.yaml", text);
      expect(read.state, text).toBe("openapi");
    }
    const read = readOpenApi("api.yml", YAML_3);
    expect(read).toMatchObject({ state: "openapi", spec: { openapi: "3.0.3" } });
  });

  it("OAV-FR-KDWT: an OpenAPI 3 document in JSON is an OpenAPI document", () => {
    expect(readOpenApi("api.json", JSON_3)).toMatchObject({
      state: "openapi",
      spec: { openapi: "3.0.0" },
    });
  });

  it("OAV-FR-KDWT: a document without a valid openapi or swagger value is not OpenAPI", () => {
    const others = [
      "name: x\nversion: 1\n",
      "openapi: 3.0\n", // a number, not a string
      "openapi: '2.0'\n",
      "openapi: '4.0.0'\n",
      "swagger: '1.2'\n",
      "swagger: 2.0\n", // a number, not the string "2.0"
      "- openapi: '3.0.0'\n", // a list, not a mapping
      "just a string\n",
      "null\n",
    ];
    for (const text of others) {
      expect(readOpenApi("api.yaml", text).state, text).toBe("other");
    }
    expect(readOpenApi("package.json", '{"name":"x","version":"1.0.0"}').state).toBe("other");
    expect(readOpenApi("a.json", '["openapi"]').state).toBe("other");
  });

  it("OAV-FR-KDWT: an empty buffer or one of white space alone is not OpenAPI", () => {
    expect(readOpenApi("api.yaml", "").state).toBe("other");
    expect(readOpenApi("api.json", "  \n\t\n").state).toBe("other");
  });

  it("OAV-FR-RXHN: a Markdown file is never an OpenAPI file", () => {
    expect(readOpenApi("api.md", YAML_3).state).toBe("other");
    expect(readOpenApi("api.MD", JSON_3).state).toBe("other");
  });

  it("OAV-FR-HFQO: a YAML syntax error gives the reason and its line", () => {
    const read = readOpenApi("api.yaml", "openapi: 3.0.3\ninfo:\n  title: x\n   bad: indent\npaths: {}\n");
    expect(read.state).toBe("error");
    if (read.state !== "error") return;
    expect(read.message.length).toBeGreaterThan(0);
    expect(read.line).toBe(3);
    // A structure that is not closed is reported at the end of the text; the
    // line is the last one that holds text.
    const open = readOpenApi("api.yaml", "openapi: 3.0.0\ninfo:\n  title: [unclosed\n\n\n");
    expect(open.state === "error" && open.line).toBe(3);
  });

  it("OAV-FR-HFQO: a JSON syntax error gives the reason", () => {
    const read = readOpenApi("api.json", '{\n  "openapi": "3.0.0",\n  oops\n}');
    expect(read.state).toBe("error");
    if (read.state !== "error") return;
    expect(read.message.length).toBeGreaterThan(0);
    // The engine of the test states a position, so a line is given.
    expect(read.line).toBe(3);
  });

  it("OAV-FR-HFQO: a YAML document with too many aliases is an error, not a freeze", () => {
    const lines = ["a: &a [x, x, x, x, x, x, x, x, x, x]"];
    for (let i = 0; i < 12; i++) {
      const prev = String.fromCharCode(97 + i);
      const next = String.fromCharCode(98 + i);
      lines.push(`${next}: &${next} [*${prev}, *${prev}, *${prev}, *${prev}, *${prev}, *${prev}, *${prev}, *${prev}, *${prev}, *${prev}]`);
    }
    const read = readOpenApi("bomb.yaml", lines.join("\n") + "\n");
    expect(read.state).toBe("error");
  });

  it("OAV-FR-KDWT: isOpenApiDocument reads the top-level value only", () => {
    expect(isOpenApiDocument({ openapi: "3.0.1" })).toBe(true);
    expect(isOpenApiDocument({ swagger: "2.0" })).toBe(true);
    expect(isOpenApiDocument({ info: { openapi: "3.0.1" } })).toBe(false);
    expect(isOpenApiDocument(null)).toBe(false);
    expect(isOpenApiDocument([{ openapi: "3.0.1" }])).toBe(false);
  });
});
