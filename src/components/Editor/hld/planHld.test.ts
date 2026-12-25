/**
 * **Plan this** from an HLD file (`HLE-hld-editor.md`): what it saves, which ID
 * it asks for, and which discussion takes the request.
 */
import { beforeEach, describe, expect, it, vi } from "vitest";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invokeMock(...args) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));

import { resetLogBufferForTest } from "../../../logging";
import type { EditSessionStore } from "../../../state/editSessions";
import { resetFactoryPostsForTest, takeFactoryPost } from "../../../state/factoryPosts";
import { configureFactoryShell, resetFactoryTabsForTest, type FactoryShellRoutes } from "../../../state/factoryTabs";
import { visibleToasts, resetToasts } from "../../../state/toasts";
import { factoryState, item, plan } from "../../../test/factoryFixtures";
import type { FactoryState } from "../../../types";
import { planHld, type HldPlanText } from "./planHld";

const PATH = "docs/HLD.md";
const SOURCE = "- **FA-1 Capture.** The card.\n- **Refunds.** The money.\n\nLoose text.";

let assign: () => Promise<unknown>;
let saved: { ok: boolean; blocked?: string };
let dirtyAfter: boolean;
const reload = vi.fn(async () => {});
const sessions = {
  flush: vi.fn(async () => saved),
  get: () => ({ buffer: SOURCE, dirty: dirtyAfter }),
  reload,
} as unknown as EditSessionStore;
const calls = (name: string) => invokeMock.mock.calls.filter((c) => c[0] === name);
const ROADMAP = { kind: "factory", surface: "roadmap", subject: null } as const;

const run = (about: Partial<HldPlanText>, state: FactoryState = factoryState({ items: [] })) =>
  planHld({
    path: PATH,
    about: { featureId: null, text: "The money.", offsetIn: (s) => s.indexOf("The money"), ...about },
    ids: new Set(["FA-1"]),
    sessions,
    plan: plan(),
    state,
  });

beforeEach(() => {
  resetLogBufferForTest();
  resetFactoryPostsForTest();
  resetFactoryTabsForTest();
  resetToasts();
  reload.mockClear();
  saved = { ok: true };
  dirtyAfter = false;
  assign = () => Promise.resolve({ id: "FA-2" });
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) => {
    if (cmd === "append_log_records") return Promise.resolve();
    if (cmd === "assign_hld_feature_id") return assign();
    if (cmd === "open_factory_discussion") return Promise.resolve({ id: "disc-r" });
    return Promise.reject(new Error(`unexpected ${cmd}`));
  });
  configureFactoryShell({ openTab: vi.fn(), relabel: vi.fn(), close: vi.fn() } as unknown as FactoryShellRoutes);
});

describe("planHld", () => {
  it("HLE-FR-KWVJ, HLE-FR-VAGT: a titled item with no ID gets one first, the tab takes it, and the request names it", async () => {
    await run({});
    expect(calls("assign_hld_feature_id")).toEqual([["assign_hld_feature_id", { path: PATH, line: 2, title: "Refunds" }]]);
    expect(reload).toHaveBeenCalledWith(PATH);
    const post = takeFactoryPost(ROADMAP);
    expect(post).toContain("the HLD feature FA-2 (docs/HLD.md)");
    expect(post).toContain("> The money.");
  });

  it("HLE-FR-KWVJ: text typed during the ID write is not replaced", async () => {
    dirtyAfter = true;
    await run({});
    expect(reload).not.toHaveBeenCalled();
    expect(takeFactoryPost(ROADMAP)).toContain("FA-2");
  });

  it("HLE-FR-KWVJ: a refusal of the ID posts nothing and shows its reason", async () => {
    assign = () => Promise.reject({ code: "hld_changed", message: "The HLD changed since you read it. Try again." });
    expect(await run({})).toBe(false);
    expect(takeFactoryPost(ROADMAP)).toBeNull();
    expect(visibleToasts().map((t) => t.level)).toEqual(["Error"]);
  });

  it("HLE-FR-HBNC: a save that is refused posts nothing", async () => {
    saved = { ok: false, blocked: "conflict" };
    expect(await run({ featureId: "FA-1" })).toBe(false);
    expect(takeFactoryPost(ROADMAP)).toBeNull();
    expect(calls("assign_hld_feature_id")).toHaveLength(0);
  });

  it("HLE-FR-VAGT: text with no title of its own asks where it belongs in the HLD", async () => {
    await run({ text: "Loose text.", offsetIn: (s) => s.indexOf("Loose") });
    expect(calls("assign_hld_feature_id")).toHaveLength(0);
    expect(takeFactoryPost(ROADMAP)).toContain("say where it belongs in the HLD");
  });

  it.each([
    ["one open feature", ["waiting"], "feature"],
    ["a merged and an open feature", ["merged", "ready"], "feature"],
    ["two open features", ["ready", "ready"], "roadmap"],
    ["only a merged feature", ["merged"], "roadmap"],
  ] as const)("HLE-FR-HQYT: with %s the request goes to the right discussion", async (_name, statuses, surface) => {
    const items = statuses.map((status, i) => item(`f${i + 1}`, "feature", { hld: ["FA-1"], status }));
    const open = `f${statuses.findIndex((s) => s !== "merged") + 1}`;
    await run({ featureId: "FA-1" }, factoryState({ items }));
    const target = surface === "feature" ? { kind: "factory" as const, surface, subject: open } : ROADMAP;
    expect(takeFactoryPost(target)).not.toBeNull();
  });
});
