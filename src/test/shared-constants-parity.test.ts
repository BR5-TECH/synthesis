import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

/**
 * The limits and the default URLs that the frontend copies from the backend.
 *
 * The UI checks a limit before it sends a value, and the backend checks it
 * again. A copy that is different refuses a value that the backend accepts, or
 * sends one that the backend refuses. This test reads the declarations from
 * the two sources, so a constant that moves or changes its name is a failure
 * that names it, and not a test that compares nothing.
 */

// Vitest runs with the project root as cwd.
const read = (path: string) => readFileSync(resolve(process.cwd(), path), "utf8");

/** The one integer that `declaration` captures in the file at `path`. */
function integerIn(path: string, name: string, declaration: RegExp): number {
  const found = [...read(path).matchAll(declaration)];
  if (found.length !== 1) {
    throw new Error(`${path} has ${found.length} declarations of ${name}; expected 1`);
  }
  return Number(found[0][1].replace(/_/g, ""));
}

const rustConstant = (path: string, name: string) =>
  integerIn(path, name, new RegExp(`^(?:pub(?:\\([a-z]+\\))? )?const ${name}: \\w+ = ([\\d_]+);`, "gm"));

const tsConstant = (path: string, name: string) =>
  integerIn(path, name, new RegExp(`^(?:export )?const ${name} = ([\\d_]+);`, "gm"));

interface SharedLimit {
  requirement: string;
  name: string;
  ts: string;
  rust: string;
  /** The name on the Rust side, when it is different. */
  rustName?: string;
}

const LIMITS: SharedLimit[] = [
  {
    requirement: "AGR",
    name: "NICKNAME_MAX",
    ts: "src/components/Agents.tsx",
    rust: "src-tauri/src/agents.rs",
  },
  {
    requirement: "AIC-FR-BXFL, AII-FR-NXAV",
    name: "CODEX_ACCESS_TOKEN_MAX_BYTES",
    ts: "src/types/agentic.ts",
    rust: "src-tauri/src/agentic.rs",
  },
  {
    requirement: "NIP-FR-FDAN, GHP-FR-HKMC",
    name: "MAX_TITLE_CHARS",
    ts: "src/state/notePublication.ts",
    rust: "src-tauri/src/github_publication/note.rs",
  },
  {
    requirement: "NIP-FR-DIXC, GHP-FR-HKMC",
    name: "MAX_BODY_CHARS",
    ts: "src/state/notePublication.ts",
    rust: "src-tauri/src/github_publication/note.rs",
  },
  {
    requirement: "RST-FR-MWAE, RSG-FR-SMOD",
    name: "STEERING_TEXT_LIMIT",
    ts: "src/state/graduation/steering.ts",
    rust: "src-tauri/src/graduation/steering.rs",
  },
  {
    requirement: "GSS-FR-IRYZ",
    name: "EXTRACTED_TEXT_LIMIT_MAX",
    ts: "src/components/AiApiExtractedTextLimitRow.tsx",
    rust: "src-tauri/src/global_settings/extracted_text_limit.rs",
    rustName: "EXTRACTED_TEXT_LIMIT_KB_MAX",
  },
];

/** AAP-FR-03: the default of each provider in the backend. `""` is no default. */
function rustBaseUrls(): Record<string, string> {
  const source = read("src-tauri/src/ai_api.rs");
  const table = /pub const PROVIDERS: &\[AiApiProvider\] = &\[\n([\s\S]*?)\n\];/.exec(source);
  if (!table) throw new Error("src-tauri/src/ai_api.rs has no PROVIDERS table");
  const out: Record<string, string> = {};
  for (const entry of table[1].split(/^ {4}AiApiProvider \{$/m).slice(1)) {
    const provider = /^\s*provider: "([^"]+)",$/m.exec(entry);
    const url = /^\s*default_base_url: (?:Some\("([^"]+)"\)|None),$/m.exec(entry);
    if (!provider || !url) {
      throw new Error(`a PROVIDERS entry has no provider or no default_base_url:\n${entry}`);
    }
    out[provider[1]] = url[1] ?? "";
  }
  return out;
}

/** AII-FR-06: the default that each tab of the UI starts with. */
function uiBaseUrls(): Record<string, string> {
  const source = read("src/components/AiIntegrations.tsx");
  const body = /^function defaultBaseUrl\([^)]*\): string \{\n([\s\S]*?)\n\}/m.exec(source);
  if (!body) throw new Error("src/components/AiIntegrations.tsx has no function defaultBaseUrl");
  const cases = body[1].matchAll(/case "([^"]+)":\s*return "([^"]*)";/g);
  return Object.fromEntries([...cases].map(([, provider, url]) => [provider, url]));
}

describe("the constants that both sides declare", () => {
  it.each(LIMITS)("$requirement: $name is the same on both sides", ({ name, ts, rust, rustName }) => {
    const backend = rustConstant(rust, rustName ?? name);
    expect(backend).toBeGreaterThan(0);
    expect(tsConstant(ts, name)).toBe(backend);
  });

  it("AII-FR-06, AAP-FR-03: each provider has the same default base URL on both sides", () => {
    const backend = rustBaseUrls();
    // An empty read on both sides would compare nothing.
    expect(Object.keys(backend).sort()).toEqual(["anthropic", "custom", "openai", "openrouter"]);
    expect(uiBaseUrls()).toEqual(backend);
  });
});
