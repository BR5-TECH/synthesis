/** The loaders of the Dashboard and the events that read them again (`DSH-dashboard.md` DSH-FR-RNTX). */
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { act, cleanup, renderHook, waitFor } from "@testing-library/react";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invokeMock(...args) }));
const listeners = vi.hoisted(() => ({}) as Record<string, ((event: { payload: unknown }) => void)[]>);
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, handler: (event: { payload: unknown }) => void) => {
    (listeners[name] ??= []).push(handler);
    return () => void (listeners[name] = (listeners[name] ?? []).filter((h) => h !== handler));
  }),
}));

import { dashboardBackend, type DashboardBackend } from "../../test/dashboardFixtures";
import { factoryState } from "../../test/factoryFixtures";
import { useDashboardData } from "./useDashboardData";

let backend: DashboardBackend;
beforeEach(() => void (backend = dashboardBackend(invokeMock, listeners)));
afterEach(cleanup);

const LOADERS = [
  "get_factory_state",
  "load_hld_index",
  "load_hld_gaps",
  "list_factory_inbox",
  "get_factory_settings",
  "load_task_coverage",
  "load_delivery_milestones",
  "get_factory_brief",
  "list_due_reminders",
];

async function loaded() {
  const { result } = renderHook(() => useDashboardData());
  await waitFor(() => expect(LOADERS.filter((cmd) => backend.calls(cmd).length === 0)).toEqual([]));
  await waitFor(() => expect(Object.values(result.current).some((part) => typeof part === "object" && part.state.loading)).toBe(false));
  invokeMock.mockClear();
  return result;
}

it.each<[string, string[]]>([
  ["factory-changed", ["get_factory_state", "load_hld_gaps", "list_factory_inbox", "load_task_coverage", "load_delivery_milestones", "get_factory_brief"]],
  ["factory-inbox-changed", ["list_factory_inbox", "get_factory_brief"]],
  ["factory-brief-changed", ["get_factory_brief"]],
  ["hld-index-changed", ["load_hld_index", "load_hld_gaps", "get_factory_settings"]],
  ["project-tree-changed", ["load_delivery_milestones"]],
  ["github-delivery-plan-changed", ["load_delivery_milestones"]],
  ["delivery-source-changed", LOADERS],
])("DSH-FR-RNTX, PRL-FR-UVZK: %s reads its own parts again", async (event, commands) => {
  await loaded();
  backend.emit(event);
  await waitFor(() => expect(LOADERS.filter((cmd) => backend.calls(cmd).length > 0)).toEqual(LOADERS.filter((cmd) => commands.includes(cmd))));
});

it("PRL-FR-UVZK: after a poll of GitHub the source is read again, and not its cache", async () => {
  await loaded();
  backend.emit("github-polling-changed");
  await waitFor(() => expect(backend.calls("load_delivery_milestones")).toEqual([{ refresh: true }]));
});

it("DSH-FR-19: a change of the worktree discards the answers that are on their way", async () => {
  const data = await loaded();
  let answer: (value: unknown) => void = () => {};
  backend.answers.get_factory_state = () => new Promise((resolve) => (answer = resolve));
  backend.emit("factory-changed");
  await waitFor(() => expect(backend.calls("get_factory_state")).toHaveLength(1));
  const old = answer;
  backend.answers.get_factory_state = factoryState({ planRevision: "of the new worktree" });
  backend.emit("worktree-context-changed");
  await waitFor(() => expect(data.current.state.state.data?.planRevision).toBe("of the new worktree"));
  await act(async () => old(factoryState({ planRevision: "of the old worktree" })));
  expect(data.current.state.state.data?.planRevision).toBe("of the new worktree");
});
