import { beforeEach, describe, expect, it, vi } from "vitest";

const calls = vi.hoisted(() => [] as Array<[string, unknown]>);
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => {
    if (cmd === "append_log_records") return Promise.resolve();
    calls.push([cmd, args]);
    if (cmd === "load_artifact_contents_by_id") return Promise.resolve({ body: "x", checksum: "c" });
    if (cmd === "save_artifact_contents") return Promise.resolve({ checksum: "c2" });
    return Promise.reject(new Error(`unexpected command ${cmd}`));
  },
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

import { artifactTransport } from "./documentTransport";
import { setStreamRemovedForTest } from "./editRedirect";
import { resetMainBranchWriteForTest } from "./mainBranchWrite";
import { streamDocKey } from "./streamDocKey";

beforeEach(() => {
  calls.length = 0;
  resetMainBranchWriteForTest();
});

describe("the transport of a stream document (ERS-FR-DOWW, EDR-FR-PUCS, EDR-FR-DNJO)", () => {
  it("EDR-FR-PUCS: a load of a stream key passes the streamId and the path", async () => {
    await artifactTransport.load(streamDocKey("s1", "a/b.md"));
    expect(calls).toEqual([["load_artifact_contents_by_id", { id: "a/b.md", streamId: "s1" }]]);
  });

  it("EDR-FR-DNJO: a save of a stream key passes the streamId, and a key of the branch passes none", async () => {
    await artifactTransport.save(streamDocKey("s1", "a/b.md"), "body");
    await artifactTransport.save("a/b.md", "body");
    expect(calls).toEqual([
      ["save_artifact_contents", { id: "a/b.md", body: "body", streamId: "s1" }],
      ["save_artifact_contents", { id: "a/b.md", body: "body" }],
    ]);
  });

  it("EDR-FR-SIZE: a save into a stream that the project no longer lists writes nothing", async () => {
    setStreamRemovedForTest("s1");
    await expect(artifactTransport.save(streamDocKey("s1", "a/b.md"), "body")).rejects.toThrow(
      /removed/,
    );
    expect(calls).toEqual([]);
  });
});
