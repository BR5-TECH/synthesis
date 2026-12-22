/**
 * The writes the author asks for outside an open overlay. **Push** shows the
 * standalone confirmation first (MBW-FR-DBGA, CHG-FR-ATLJ). The actions of the
 * Changes panel write the `synthesis` branch alone and show none (MBW-FR-QWNS,
 * DRP-FR-MKCP).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, renderHook, screen, waitFor } from "@testing-library/react";

import { MainBranchWriteHost } from ".";
import { CommitMessageModal } from "../CommitMessageModal";
import { createDraftTabActions } from "../../hooks/shell/draftActions";
import { createDraftActions, type DraftActionDeps } from "../draftsActions";
import { useGitTransferState } from "../../hooks/useGitTransfer";
import { resetLogBufferForTest } from "../../logging";
import { mainGuard, scriptedReads } from "../../test/mainBranchWriteFixtures";
import type { DraftSummary } from "../../types";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: () => Promise.resolve(() => {}),
}));

const DRAFT = { id: "d-1", name: "Untitled", promptPath: "Untitled.md" };

beforeEach(() => {
  resetLogBufferForTest();
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) => {
    if (cmd === "create_draft") return Promise.resolve({ draft: DRAFT, file: "Untitled.md" });
    if (cmd === "delete_draft" || cmd === "set_draft_status" || cmd === "rename_draft")
      return Promise.resolve(DRAFT);
    if (cmd === "create_drafts_folder" || cmd === "rename_drafts_folder")
      return Promise.resolve({ path: "Specs" });
    if (cmd === "delete_drafts_folder") return Promise.resolve();
    if (cmd === "push_current_branch") return Promise.resolve();
    if (cmd === "commit_paths")
      return Promise.resolve({ commitId: "abc1234", committedPaths: ["a.md"] });
    if (cmd === "get_upstream_sync_state")
      return Promise.resolve({ hasRemote: true, hasUpstream: true, ahead: 1, behind: 0 });
    if (cmd === "append_log_records") return Promise.resolve();
    return Promise.reject(new Error(`unexpected command ${cmd}`));
  });
});
afterEach(cleanup);

const calls = (cmd: string) => invokeMock.mock.calls.filter((c) => c[0] === cmd);

function draftTabActions() {
  return createDraftTabActions({
    drafts: { select: vi.fn(), setPromptPath: vi.fn(), get: vi.fn() } as never,
    tabsRef: { current: [] },
    setTabs: vi.fn(),
    setActiveTab: vi.fn(),
    activateTab: vi.fn(),
    bumpDrafts: vi.fn(),
  });
}

function draftActions(over: Partial<DraftActionDeps> = {}) {
  const deps = {
    panel: { expandAll: vi.fn(), reparentExpanded: vi.fn() },
    inlineCommitting: { current: false },
    setInlineCommitting: vi.fn(),
    drafts: [],
    childFolders: new Map(),
    inline: null,
    inlineText: "",
    openInline: vi.fn(),
    closeInline: vi.fn(),
    setInlineError: vi.fn(),
    setOverlay: vi.fn(),
    setSelected: vi.fn(),
    setAnnouncement: vi.fn(),
    focusNext: { current: null },
    run: async (_key: string, work: () => Promise<void>) => {
      await work();
      return true;
    },
    reload: async () => null,
    onOpenDraft: vi.fn(),
    onCreateDraft: vi.fn(),
    onDraftDeleted: vi.fn(),
    onDraftRenamed: vi.fn(),
    onDraftChanged: vi.fn(),
    ...over,
  } as unknown as DraftActionDeps;
  return createDraftActions(deps);
}

describe("the Changes panel on an unconfirmed main branch (DRP-FR-MKCP)", () => {
  const draft = { id: "d-1", name: "Untitled", status: "active" } as DraftSummary;
  const inline = (value: unknown) =>
    draftActions({ drafts: [draft], inline: value, inlineText: "New" } as Partial<DraftActionDeps>);

  it.each<[string, string, () => Promise<unknown>]>([
    ["+ Change", "create_draft", () => draftTabActions().createDraft({ folder: "Specs" })],
    ["Delete", "delete_draft", () => draftActions().doDeleteDraft(draft)],
    ["Archive", "set_draft_status", () => draftActions().toggleArchived(draft)],
    ["Restore", "set_draft_status", () => draftActions().toggleArchived({ ...draft, status: "archived" })],
    ["Rename", "rename_draft", () => inline({ kind: "rename-draft", id: "d-1" }).commitInline()],
    ["New Folder", "create_drafts_folder", () => inline({ kind: "new-folder", parent: "" }).commitInline()],
    ["Rename a folder", "rename_drafts_folder", () => inline({ kind: "rename-folder", path: "Old" }).commitInline()],
    ["Delete a folder", "delete_drafts_folder", () => draftActions().doDeleteFolder("Specs")],
  ])("DRP-FR-MKCP, MBW-FR-QWNS: %s runs at once, reads no guard, and asks nothing", async (_name, cmd, act_) => {
    const reads = scriptedReads(mainGuard());
    render(<MainBranchWriteHost />);

    await act(async () => {
      await act_();
    });
    expect(calls(cmd)).toHaveLength(1);
    expect(reads.reads).toEqual([]);
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });
});

describe("the push (CHG-FR-ATLJ)", () => {
  it("CHG-FR-ATLJ: a push reads the guard of the current branch before it invokes push current branch, and a cancel pushes nothing", async () => {
    const reads = scriptedReads(mainGuard());
    render(<MainBranchWriteHost />);
    const { result } = renderHook(() => useGitTransferState({ enabled: true }));
    await waitFor(() => expect(result.current.sync).not.toBeNull());

    let outcome: unknown;
    const cancelled = result.current.pushBranch().then((value) => (outcome = value));
    await screen.findByRole("dialog");
    expect(result.current.running).toBe(false);
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    await act(async () => {
      await cancelled;
    });
    expect(outcome).toMatchObject({ ok: false, cause: "cancelled" });
    expect(calls("push_current_branch")).toHaveLength(0);

    const pushed = result.current.pushBranch().then((value) => (outcome = value));
    await screen.findByRole("dialog");
    fireEvent.click(screen.getByRole("button", { name: "Confirm write to main" }));
    await act(async () => {
      await pushed;
    });
    expect(outcome).toEqual({ ok: true });
    expect(calls("push_current_branch")).toHaveLength(1);
    expect(reads.reads[0]).toEqual({ branch: null, refresh: false });
  });

  it("CHG-FR-ATLJ: a confirmation that the commit window took for the same branch covers the push", async () => {
    scriptedReads(mainGuard({ confirmed: true }));
    render(<MainBranchWriteHost />);
    const { result } = renderHook(() => useGitTransferState({ enabled: true }));
    let outcome: unknown;
    await act(async () => {
      outcome = await result.current.pushBranch();
    });
    expect(outcome).toEqual({ ok: true });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("CHG-FR-ATLJ, MBW-FR-ILFN: the confirmation that the commit window took covers the push step of Commit & Push", async () => {
    const reads = scriptedReads(mainGuard());
    render(<MainBranchWriteHost />);
    const onCommitted = vi.fn();
    render(
      <CommitMessageModal
        files={[{ path: "a.md", untracked: false }]}
        onClose={vi.fn()}
        onCommitted={onCommitted}
      />,
    );
    fireEvent.click(await screen.findByRole("button", { name: "Confirm write to main" }));
    fireEvent.change(screen.getByLabelText("Commit message"), { target: { value: "msg" } });
    await waitFor(() => expect(screen.getByRole("button", { name: /^Commit/ })).toBeEnabled());
    fireEvent.click(screen.getByRole("button", { name: /^Commit/ }));
    await waitFor(() => expect(onCommitted).toHaveBeenCalled());

    const { result } = renderHook(() => useGitTransferState({ enabled: true }));
    let outcome: unknown;
    await act(async () => {
      outcome = await result.current.pushBranch();
    });
    expect(outcome).toEqual({ ok: true });
    expect(screen.queryByRole("dialog", { name: /Write to/ })).not.toBeInTheDocument();
    expect(reads.confirms).toEqual(["main"]);
    expect(calls("push_current_branch")).toHaveLength(1);
  });
});
