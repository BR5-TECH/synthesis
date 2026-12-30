import { beforeEach, describe, expect, it, vi } from "vitest";
import { act, renderHook, waitFor } from "@testing-library/react";
import { useState } from "react";

import { useEditRedirectTabs, redirectedTab } from "./useEditRedirectTabs";
import { EditSessionStore } from "../../state/editSessions";
import { applyRedirect, resetMainBranchWriteForTest } from "../../state/mainBranchWrite";
import { isStreamRemoved, resetEditRedirectForTest } from "../../state/editRedirect";
import { streamDocKey } from "../../state/streamDocKey";
import { openLanded } from "../../state/streamFiles";
import { otherCommand } from "../../test/invokeMocks";
import type { EditRedirect, Tab } from "../../types";

const live = vi.hoisted(() => ({ streams: [] as unknown[] }));
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string) =>
    cmd === "list_work_streams"
      ? Promise.resolve(live.streams)
      : cmd === "open_artifact_by_id"
        ? Promise.resolve({ artifactType: "spec" })
        : otherCommand(cmd),
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const STREAM: EditRedirect = {
  kind: "stream",
  streamId: "s1",
  streamName: "docs-pass",
  streamBranch: "synthesis-work/stream/docs-pass",
};
const BRANCH_TAB: Tab = { id: "art:specs/a.md", label: "a.md", kind: "editor", artifactId: "specs/a.md" };

function setup(initial: Tab[]) {
  const sessions = new EditSessionStore();
  const activate = vi.fn();
  const hook = renderHook(() => {
    const [tabs, setTabs] = useState<Tab[]>(initial);
    const [pinned, setPinned] = useState<ReadonlySet<string>>(new Set());
    useEditRedirectTabs({ tabs, setTabs, activateTab: activate, setPinnedTabs: setPinned, sessions });
    return { tabs, pinned };
  });
  return { hook, activate, sessions };
}

beforeEach(() => {
  resetMainBranchWriteForTest();
  resetEditRedirectForTest();
  live.streams = [];
});

describe("the tabs of the edit redirect (EDR-FR-XKWB, EDR-FR-HVLA, EDR-FR-SIZE)", () => {
  it("EDR-FR-XKWB: a redirected tab carries the stream id, the key of the stream and the label in words", () => {
    const tab = redirectedTab(BRANCH_TAB, "specs/a.md", STREAM, "main");
    expect(tab).toMatchObject({
      id: `art:${streamDocKey("s1", "specs/a.md")}`,
      label: "a.md · on stream docs-pass",
      artifactId: streamDocKey("s1", "specs/a.md"),
      streamId: "s1",
    });
    expect(tab.tooltip).toContain("edits go to the stream docs-pass, and not to main");
    expect(redirectedTab(tab, "specs/a.md", { kind: "direct" }, "main")).toEqual(BRANCH_TAB);
  });

  it("EDR-FR-PUCS, EDR-FR-HVLA: a stream choice moves the tab to the stream key, and a direct choice moves it back", async () => {
    const { hook, activate } = setup([BRANCH_TAB]);
    act(() => applyRedirect(STREAM, "specs/a.md", "main"));
    const key = streamDocKey("s1", "specs/a.md");
    await waitFor(() => expect(hook.result.current.tabs[0].artifactId).toBe(key));
    expect(hook.result.current.tabs).toHaveLength(1);
    expect(hook.result.current.tabs[0].streamId).toBe("s1");
    expect(activate).toHaveBeenCalledWith(`art:${key}`);
    act(() => applyRedirect({ kind: "direct" }, key, "main"));
    await waitFor(() => expect(hook.result.current.tabs[0].artifactId).toBe("specs/a.md"));
    expect(hook.result.current.tabs[0].streamId).toBeUndefined();
  });

  it("EDR-FR-HVLA: when the tab of the stream exists, the second open focuses it and the branch tab closes", async () => {
    const key = streamDocKey("s1", "specs/a.md");
    const open = redirectedTab(BRANCH_TAB, "specs/a.md", STREAM, "main");
    const { hook, activate } = setup([BRANCH_TAB, open]);
    act(() => applyRedirect(STREAM, "specs/a.md", "main"));
    await waitFor(() => expect(hook.result.current.tabs).toHaveLength(1));
    expect(hook.result.current.tabs[0].artifactId).toBe(key);
    expect(activate).toHaveBeenCalledWith(`art:${key}`);
  });

  it("PCR-FR-ZSVJ, EDR-FR-HVLA, TAB-FR-SZGD: the file of an accepted edit opens in a typed tab of its stream, one time", async () => {
    const { hook, activate } = setup([]);
    const open = openLanded({ name: "docs-pass", branch: "b", destination: { kind: "stream", streamId: "s1" } }, "specs/a.md")!;
    act(open);
    act(open);
    const key = streamDocKey("s1", "specs/a.md");
    await waitFor(() => expect(hook.result.current.tabs[0].type).toBe("spec"));
    expect(hook.result.current.tabs.map((t) => t.artifactId)).toEqual([key]);
    expect(activate).toHaveBeenLastCalledWith(`art:${key}`);
  });

  it("EDR-FR-SIZE: a tab whose stream the project no longer lists says so in words and keeps its stream", async () => {
    const tab = redirectedTab(BRANCH_TAB, "specs/a.md", STREAM, "main");
    live.streams = [];
    const { hook } = setup([tab]);
    await waitFor(() => expect(isStreamRemoved("s1")).toBe(true));
    await waitFor(() => expect(hook.result.current.tabs[0].streamGone).toBe(true));
    expect(hook.result.current.tabs[0].label).toBe("a.md · stream docs-pass removed");
    expect(hook.result.current.tabs[0].streamId).toBe("s1");
  });
});
