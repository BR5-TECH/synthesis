/** What the Dashboard does not do again (`DSH-dashboard.md`, non-functional requirements). */
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invokeMock(...args) }));
const listeners = vi.hoisted(() => ({}) as Record<string, ((event: { payload: unknown }) => void)[]>);
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, handler: (event: { payload: unknown }) => void) => {
    (listeners[name] ??= []).push(handler);
    return () => void (listeners[name] = (listeners[name] ?? []).filter((h) => h !== handler));
  }),
}));
/** The text of each parse. */
const parsed = vi.hoisted(() => [] as string[]);
vi.mock("../../diff/markdown", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../diff/markdown")>();
  return { ...actual, parseInline: (text: string) => (parsed.push(text), actual.parseInline(text)) };
});
vi.mock("./side/DocumentView", () => ({ DocumentView: () => null }));

import { EditSessionStore } from "../../state/editSessions";
import { resetLayoutPreferencesCache } from "../../state/layoutPreferences";
import { dashboardBackend, NOW, said, type DashboardBackend } from "../../test/dashboardFixtures";
import { Dashboard } from "./index";

let backend: DashboardBackend;
beforeEach(() => {
  resetLayoutPreferencesCache();
  backend = dashboardBackend(invokeMock, listeners);
});
afterEach(cleanup);

it("a key press and a new message read no earlier message again", async () => {
  backend.comments = [said("me", "First.", 9), said("gerald", "Second.", 8)];
  const none = () => {};
  render(<Dashboard sessions={new EditSessionStore()} projectKey="/p" clock={() => NOW} onOpenFile={none} onOpenRun={none} onOpenRuns={none} onShowDeliveryItem={none} />);
  await screen.findByText("Second.");
  parsed.length = 0;
  fireEvent.change(screen.getByRole("textbox"), { target: { value: "What is next?" } });
  expect(parsed).toEqual([]);
  backend.comments = [...backend.comments, said("me", "Third.", 1)];
  backend.emit("discussion-changed", structuredClone(backend.thread()));
  await screen.findByText("Third.");
  expect(parsed).toEqual(["Third."]);
});
