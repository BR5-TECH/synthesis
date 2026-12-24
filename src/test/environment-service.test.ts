/**
 * Conformance tests for the package of the environment service
 * (`specifications/infra/RNB-remote-service-build.md`).
 *
 * The script, the workflow, and the laptop each name the hosts, and the script
 * repeats two versions of `src-tauri/Cargo.toml`. A difference shows only on a
 * host of an author.
 */
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import { parse } from "yaml";

const read = (path: string): string => readFileSync(resolve(process.cwd(), path), "utf8");
const script = read("tools/environment-service/package.sh");
const manifest = read("src-tauri/Cargo.toml");
const workflow = parse(read(".github/workflows/environment-service.yml"));
const HOSTS = ["linux-aarch64", "linux-x86_64", "macos-aarch64", "macos-x86_64"];

const all = (text: string, pattern: RegExp): string[] =>
  [...text.matchAll(pattern)].map((match) => match[1]).sort();

describe("the package of the environment service", () => {
  it("RNB-FR-SBOX, RNB-FR-ONNX: has the runtimes that the program is built for", () => {
    const sandbox = /^sandbox_version=(\S+)$/m.exec(script)?.[1];
    expect(manifest).toContain(`microsandbox = { version = "=${sandbox}"`);
    const onnx = /^onnx_version=1\.(\d+)\./m.exec(script)?.[1];
    expect(manifest).toMatch(new RegExp(`"api-${onnx}"`));
  });

  it("RNB-FR-RLSE: the script, the release, and the laptop name the same hosts", () => {
    expect(all(script, /^ {2}((?:linux|macos)-\w+)\)/gm)).toEqual(HOSTS);
    const built = workflow.jobs.build.strategy.matrix.include as { target: string }[];
    expect(built.map((host) => host.target).sort()).toEqual(HOSTS);
    const laptop = read("src-tauri/src/environment/laptop/install.rs");
    expect(all(laptop, /=> Some\("([^"]+)"\)/g)).toEqual(HOSTS);
  });

  it("CIP-FR-ENVS: only a published release starts it, and only one job writes to the release", () => {
    expect(workflow.on).toEqual({ release: { types: ["published"] } });
    expect(workflow.permissions).toEqual({ contents: "read" });
    expect(workflow.jobs.build.permissions).toBeUndefined();
    expect(workflow.jobs.publish.permissions).toEqual({ contents: "write" });
  });

  it("RNB-FR-RLSE: the release gets no package before each one is built and checked", () => {
    expect(workflow.jobs.publish.needs).toBe("build");
    const steps = workflow.jobs.build.steps as { run?: string; uses?: string }[];
    const checked = steps.findIndex((step) => step.run?.includes("synthesis-host check"));
    const kept = steps.findIndex((step) => step.uses?.startsWith("actions/upload-artifact"));
    expect(checked).toBeGreaterThan(0);
    expect(kept).toBeGreaterThan(checked);
  });
});
