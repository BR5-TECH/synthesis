/**
 * The typed wrappers of the Factory operations. Each wrapper names the command
 * and the arguments of its core spec (`FOR-factory-orchestrator.md`,
 * `DIB-decision-inbox.md`, `SPL-spend-and-limits.md`, `HLI-hld-index.md`
 * contract surfaces), in the camelCase form that Tauri maps to snake_case.
 */
import { beforeEach, describe, expect, it, vi } from "vitest";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

import * as factory from "./factory";

/** The commands that this file calls. Each other command is refused, as the backend refuses it. */
const KNOWN = new Set([
  "get_factory_state",
  "approve_factory_item",
  "revoke_factory_approval",
  "link_task_text",
  "add_feature_tasks",
  "set_factory_autonomy",
  "start_factory_runs",
  "release_factory_hold",
  "list_maintainer_actions",
  "restart_factory_item",
  "send_back_factory_item",
  "pause_factory",
  "resume_factory",
  "set_factory_item_profile",
  "load_feature_stories",
  "preview_queue_change",
  "apply_queue_change",
  "decide_queue_proposal",
  "get_factory_settings",
  "set_factory_settings",
  "list_factory_inbox",
  "accept_inbox_recommendations",
  "reject_inbox_item",
  "load_factory_spend",
  "set_factory_limit",
  "load_hld_index",
  "load_hld_trace",
  "load_hld_gaps",
]);

beforeEach(() => {
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) => {
    if (cmd === "append_log_records") return Promise.resolve();
    return KNOWN.has(cmd) ? Promise.resolve({}) : Promise.reject(new Error(`unexpected ${cmd}`));
  });
});

/** The calls of the wrapper, with no log write. */
const commandCalls = () => invokeMock.mock.calls.filter((c) => c[0] !== "append_log_records");
const call = () => commandCalls()[0];

describe("Factory command wrappers", () => {
  it.each([
    ["get_factory_state", () => factory.getFactoryState(), undefined],
    [
      "approve_factory_item",
      () => factory.approveFactoryItem("f1", "rev-1"),
      { itemId: "f1", planRevision: "rev-1" },
    ],
    ["revoke_factory_approval", () => factory.revokeFactoryApproval("f1"), { itemId: "f1" }],
    [
      "link_task_text",
      () => factory.linkTaskText("t1", { kind: "task", taskId: "d1" }),
      { itemId: "t1", taskText: { kind: "task", taskId: "d1" } },
    ],
    [
      "add_feature_tasks",
      () => factory.addFeatureTasks("f1", "rev-1", [{ taskId: "d1", after: ["t1"] }], true),
      { featureId: "f1", planRevision: "rev-1", order: [{ taskId: "d1", after: ["t1"] }], approve: true },
    ],
    [
      "set_factory_autonomy",
      () => factory.setFactoryAutonomy({ kind: "item", itemId: "m1" }, null),
      { scope: { kind: "item", itemId: "m1" }, level: null },
    ],
    [
      "start_factory_runs",
      () => factory.startFactoryRuns(["t1"], [{ itemId: "t2", until: ["t1"] }]),
      { itemIds: ["t1"], hold: [{ itemId: "t2", until: ["t1"] }] },
    ],
    ["release_factory_hold", () => factory.releaseFactoryHold("t1"), { itemId: "t1" }],
    ["list_maintainer_actions", () => factory.listMaintainerActions("r1"), { runId: "r1", since: null }],
    ["restart_factory_item", () => factory.restartFactoryItem("t1"), { itemId: "t1" }],
    [
      "send_back_factory_item",
      () => factory.sendBackFactoryItem("t1", "Wrong label"),
      { itemId: "t1", instruction: "Wrong label" },
    ],
    ["pause_factory", () => factory.pauseFactory("author"), { reason: "author" }],
    ["resume_factory", () => factory.resumeFactory(), {}],
    [
      "set_factory_item_profile",
      () => factory.setFactoryItemProfile("t1", "review", null),
      { itemId: "t1", role: "review", profile: null },
    ],
    ["load_feature_stories", () => factory.loadFeatureStories("f1"), { itemId: "f1" }],
    [
      "preview_queue_change",
      () => factory.previewQueueChange([{ kind: "set_priority", itemId: "t1", priority: "high" }]),
      { change: [{ kind: "set_priority", itemId: "t1", priority: "high" }] },
    ],
    [
      "apply_queue_change",
      () => factory.applyQueueChange([{ kind: "add_edge", from: "t1", to: "t2" }], "rev-2"),
      { change: [{ kind: "add_edge", from: "t1", to: "t2" }], planRevision: "rev-2" },
    ],
    [
      "decide_queue_proposal",
      () => factory.decideQueueProposal("p1", "accept", "rev-3"),
      { proposalId: "p1", decision: "accept", planRevision: "rev-3" },
    ],
    ["get_factory_settings", () => factory.getFactorySettings(), undefined],
    ["list_factory_inbox", () => factory.listFactoryInbox(), undefined],
    [
      "accept_inbox_recommendations",
      () => factory.acceptInboxRecommendations([{ id: "hld_hunk:p1", answer: "accept", basis: "b" }]),
      { items: [{ id: "hld_hunk:p1", answer: "accept", basis: "b" }] },
    ],
    [
      "reject_inbox_item",
      () => factory.rejectInboxItem("go:f1", "b", { inboxId: "go:f1", reason: "Done." }),
      { id: "go:f1", basis: "b", decidedAt: { inboxId: "go:f1", reason: "Done." } },
    ],
    [
      "load_factory_spend",
      () => factory.loadFactorySpend({ kind: "release", name: "R1" }),
      { scope: { kind: "release", name: "R1" } },
    ],
    [
      "set_factory_limit",
      () => factory.setFactoryLimit({ kind: "milestone", itemId: "m1" }, { money: 120, tokens: null }),
      { scope: { kind: "milestone", itemId: "m1" }, limit: { money: 120, tokens: null } },
    ],
    ["load_hld_index", () => factory.loadHldIndex(), undefined],
    ["load_hld_trace", () => factory.loadHldTrace("FA-1"), { featureId: "FA-1" }],
    ["load_hld_gaps", () => factory.loadHldGaps(), undefined],
  ] as const)("FOR, DIB, SPL, HLI contract: %s", async (command, run, args) => {
    await run();
    expect(commandCalls()).toHaveLength(1);
    expect(call()[0]).toBe(command);
    expect(call()[1]).toEqual(args);
  });

  it("FOR-FR-KQRA: set_factory_settings sends the whole settings record", async () => {
    const settings = {
      hldPaths: null,
      components: [{ name: "server", path: "server" }],
      roles: { planning: null, floor: "a1", reconcile: null, architecture: null },
      proofOfDelivery: true,
      autonomy: "step" as const,
      mergeRule: "ask" as const,
      itemAutonomy: [],
    };
    await factory.setFactorySettings(settings);
    expect(call()).toEqual(["set_factory_settings", { settings }]);
  });
});
