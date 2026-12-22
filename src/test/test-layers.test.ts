/**
 * Conformance tests for the nextest profiles of the test layers
 * (`specifications/infra/TLR-test-layers.md`).
 *
 * A filter that names a moved module excludes nothing, and a filter that is too
 * wide hides tests from each local run. Both stay green, so they are checked
 * here.
 */
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

import { ROOT } from "./ciWorkflowModel";

/**
 * Each L3 module (TLR-FR-RKGV): its path, a file that holds its tests, the file
 * that declares it, and the declaration.
 */
const L3_MODULES = [
  {
    module: "graduation::tests::e2e",
    tests: "graduation/tests/e2e/journeys.rs",
    parent: "graduation/tests/mod.rs",
    declaration: "mod e2e;",
  },
  {
    module: "tools::agent_exec::tests::mock_tests",
    tests: "tools/agent_exec/mock_tests/claude_turns.rs",
    parent: "tools/agent_exec/tests/mod.rs",
    declaration: "mod mock_tests;",
  },
  {
    module: "terminals::tmux::real_tests",
    tests: "terminals/tmux/real_tests.rs",
    parent: "terminals/tmux.rs",
    declaration: "mod real_tests;",
  },
];

const read = (path: string): string => readFileSync(resolve(ROOT, "src-tauri", path), "utf8");

const [defaultProfile, ciProfile = ""] = read(".config/nextest.toml").split("[profile.ci]");

describe("the nextest profiles of src-tauri", () => {
  it("TLR-FR-RKGV: every L3 module is at its path and holds tests", () => {
    for (const { module, tests, parent, declaration } of L3_MODULES) {
      expect(read(`src/${parent}`).split("\n"), module).toContain(declaration);
      expect(read(`src/${tests}`), module).toMatch(/^\s*#\[(tokio::)?test/m);
    }
  });

  it("TLR-FR-XNOR, GTE-FR-OYTZ: the default profile excludes the L3 modules and nothing else", () => {
    const filter = defaultProfile.match(/^default-filter = '''([\s\S]*?)'''/m)?.[1];
    const excluded = L3_MODULES.map(({ module }) => `test(/^${module}::/)`).join("|");
    expect(filter?.replace(/\s/g, "")).toBe(`not(${excluded})`);
  });

  it("TLR-FR-GDWK: a setup script builds the mock CLI, and no test does", () => {
    expect(ciProfile).toMatch(/^command = 'cargo build --locked --manifest-path \S*agentic-cli-mock\/Cargo.toml'$/m);
    expect(ciProfile).toMatch(/^\[\[profile\.default\.scripts\]\]$/m);
    expect(read("src/tools/agent_exec/mock_binary.rs")).not.toContain("Command::new");
  });

  it("TLR-FR-NJUP, GTE-FR-OYTZ: the ci profile runs every test", () => {
    expect(ciProfile).toMatch(/^default-filter = 'all\(\)'$/m);
  });
});
