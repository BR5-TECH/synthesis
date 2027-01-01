/** The HLD of the shell follows the project and the worktree (`HPN-hld-panel.md`). */
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { act, cleanup, renderHook, waitFor } from "@testing-library/react";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invokeMock(...args) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));

import { resetLogBufferForTest } from "../logging";
import { resetHldIndexForTest, useHldIndex } from "../state/hldIndex";
import { resetHldPanel, setHldPanelText, showGapsInHldPanel, useHldPanelState } from "../state/hldPanel";
import { hldIndex } from "../test/factoryFixtures";
import { useFactoryShell } from "./useFactoryShell";
import type { useShellSession } from "./useShellSession";

beforeEach(() => {
  resetLogBufferForTest();
  resetHldIndexForTest();
  resetHldPanel();
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) => {
    if (cmd === "load_hld_index") return Promise.resolve(hldIndex());
    return cmd === "append_log_records" ? Promise.resolve() : Promise.reject(new Error(`unexpected ${cmd}`));
  });
});
afterEach(cleanup);

it("HPN-FR-QWJE, HPN-FR-HUVN: another worktree starts from Outline with an empty filter, and its own index is read", async () => {
  const session = (contentRootEpoch: number) => ({ projectPath: "/p", contentRootEpoch }) as unknown as ReturnType<typeof useShellSession>;
  const { result, rerender } = renderHook(
    ({ epoch }: { epoch: number }) => {
      useFactoryShell(session(epoch), vi.fn(), vi.fn());
      return { panel: useHldPanelState(), index: useHldIndex() };
    },
    { initialProps: { epoch: 0 } },
  );
  await waitFor(() => expect(result.current.index.files).toHaveLength(2));
  act(() => {
    showGapsInHldPanel();
    setHldPanelText("refund");
  });
  rerender({ epoch: 0 });
  expect(result.current.panel).toMatchObject({ view: "gaps", text: "refund" });
  rerender({ epoch: 1 });
  expect(result.current.panel).toMatchObject({ view: "outline", text: "" });
  // The documents of the other worktree do not stay until the answer.
  expect(result.current.index.files).toHaveLength(0);
  await waitFor(() => expect(result.current.index.files).toHaveLength(2));
  expect(invokeMock.mock.calls.filter((c) => c[0] === "load_hld_index")).toHaveLength(2);
});
