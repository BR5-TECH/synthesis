/**
 * **Plan this** from an HLD file (`HLE-hld-editor.md`): what it saves, what the
 * request says, and which discussion takes it.
 */
import { beforeEach, describe, expect, it, vi } from "vitest";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invokeMock(...args) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));

import { resetLogBufferForTest } from "../../../logging";
import type { EditSessionStore } from "../../../state/editSessions";
import { resetFactoryPostsForTest, takeFactoryPost } from "../../../state/factoryPosts";
import { configureFactoryShell, resetFactoryTabsForTest, type FactoryShellRoutes } from "../../../state/factoryTabs";
import { resetToasts } from "../../../state/toasts";
import { factoryState, item, plan } from "../../../test/factoryFixtures";
import type { FactoryState } from "../../../types";
import { planHld } from "./planHld";

const PATH = "docs/HLD.md";
const ROADMAP = { kind: "factory", surface: "roadmap", subject: null } as const;

let saved: { ok: boolean; blocked?: string };
const sessions = { flush: vi.fn(async () => saved) } as unknown as EditSessionStore;

const run = (part: string | null, text: string, linked: string[] = [], state: FactoryState = factoryState({ items: [] })) =>
  planHld({ path: PATH, part, text, linked, sessions, plan: plan(), state });

beforeEach(() => {
  resetLogBufferForTest();
  resetFactoryPostsForTest();
  resetFactoryTabsForTest();
  resetToasts();
  saved = { ok: true };
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) => {
    if (cmd === "append_log_records") return Promise.resolve();
    if (cmd === "open_factory_discussion") return Promise.resolve({ id: "disc-r" });
    return Promise.reject(new Error(`unexpected ${cmd}`));
  });
  configureFactoryShell({ openTab: vi.fn(), relabel: vi.fn(), close: vi.fn() } as unknown as FactoryShellRoutes);
});

describe("planHld", () => {
  it.each([
    ["a part and a selection", "FA-1", "The money.", ['Plan the HLD part "FA-1" of docs/HLD.md.\n\n> The money.\n\n']],
    ["a part with no selection", "FA-1", "", ['Plan the HLD part "FA-1" of docs/HLD.md.\n\nAnswer with one package']],
    ["text in no part", null, "The money.", ["Plan this text of docs/HLD.md:\n\n> The money."]],
  ])("HLE-FR-VAGT: %s", async (_name, part, text, expected) => {
    await run(part, text);
    const post = takeFactoryPost(ROADMAP);
    for (const line of expected) expect(post).toContain(line);
  });

  it("HLE-FR-HBNC: a save that is refused posts nothing", async () => {
    saved = { ok: false, blocked: "conflict" };
    expect(await run("FA-1", "")).toBe(false);
    expect(takeFactoryPost(ROADMAP)).toBeNull();
  });

  it.each([
    ["one open feature", ["waiting"], "feature"],
    ["a merged and an open feature", ["merged", "ready"], "feature"],
    ["two open features", ["ready", "ready"], "roadmap"],
    ["only a merged feature", ["merged"], "roadmap"],
  ] as const)("HLE-FR-HQYT: with %s the request goes to the right discussion", async (_name, statuses, surface) => {
    const items = statuses.map((status, i) => item(`f${i + 1}`, "feature", { status }));
    const open = `f${statuses.findIndex((s) => s !== "merged") + 1}`;
    await run("FA-1", "", items.map((i) => i.itemId), factoryState({ items }));
    const target = surface === "feature" ? { kind: "factory" as const, surface, subject: open } : ROADMAP;
    const post = takeFactoryPost(target);
    expect(post).not.toBeNull();
    expect(post).toContain("FA-1");
  });
});
