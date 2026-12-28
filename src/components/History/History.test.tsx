/**
 * The version list and the History detail tab over a mocked backend
 * (`../../../specifications/ui/HVW-history-viewer.md`).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { CHANGES_UPDATED } from "../../events";
import { resetLogBufferForTest } from "../../logging";
import { resetAppPreferencesCache } from "../../state/appPreferences";
import { resetDiffModes } from "../../state/diffModes";
import { EditSessionStore } from "../../state/editSessions";
import { FlowSessionStore } from "../../state/flowSessions";
import { otherCommand } from "../../test/invokeMocks";
import { item, plan } from "../../test/flowPlanFixtures";
import { treeCommand } from "../../test/treeCommands";
import type {
  EntityVersion,
  EntityVersions,
  HistoryEntity,
  OpenableArtifact,
  TreeNode,
  VersionDetail,
} from "../../types";
import { HistoryPanel } from "./HistoryPanel";
import { VersionView, type RestoreVersion } from "./VersionView";
import { restoreBlock } from "./words";

const invoke = vi.hoisted(() => vi.fn());
const listeners = vi.hoisted(() => new Map<string, (event: { payload: unknown }) => void>());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (event: string, handler: (event: { payload: unknown }) => void) => {
    listeners.set(event, handler);
    return () => {};
  }),
}));

const version = (n: number, over: Partial<EntityVersion> = {}): EntityVersion => ({
  hash: `${n}`.repeat(40),
  shortHash: `${n}`.repeat(7),
  commitMessage: `Change ${n}`,
  author: "Ada",
  timestamp: 1_700_000_000 + n * 60,
  path: "docs/a.md",
  status: "modified",
  isCurrent: false,
  ...over,
});
const versions = (...list: EntityVersion[]): EntityVersions => ({
  versions: list,
  truncated: false,
  unread: false,
  branch: "feature",
});
const THREE = versions(version(3, { isCurrent: true }), version(2), version(1, { status: "added", path: "a.md" }));
const text = (over: Partial<VersionDetail> = {}): VersionDetail => ({
  kind: "text",
  version: version(2),
  other: version(1),
  otherIsNewer: false,
  revisions: { old: "old line\n", new: "new line\n", isBinary: false },
  ...over,
});

let list: () => Promise<EntityVersions>;
let detail: (compareTo: string) => VersionDetail;

beforeEach(() => {
  resetLogBufferForTest();
  resetDiffModes();
  resetAppPreferencesCache();
  listeners.clear();
  list = async () => THREE;
  detail = () => text();
  invoke.mockReset();
  invoke.mockImplementation((cmd: string, args: { compareTo: string }) => {
    if (cmd === "list_versions_for_entity") return list();
    if (cmd === "load_version_detail") return (async () => detail(args.compareTo))();
    if (cmd === "load_app_preferences") return Promise.resolve({});
    if (cmd === "load_delivery_layout") return Promise.resolve({ items: {} });
    return otherCommand(cmd);
  });
});
afterEach(cleanup);

const calls = (cmd: string) => invoke.mock.calls.filter((call) => call[0] === cmd);
const FILE = { id: "docs/a.md", name: "a.md" };

describe("the version list", () => {
  it("HVW-FR-01, HVW-FR-RXKD, HVW-FR-02: lists the versions and opens the one that is clicked", async () => {
    const onOpen = vi.fn();
    list = async () =>
      versions(version(3, { status: "deleted" }), version(2), version(1, { path: "a.md" }));
    render(<HistoryPanel entity={{ ...FILE, shownHash: version(2).hash }} onOpenVersion={onOpen} />);

    const rows = within(await screen.findByRole("list", { name: "Versions of a.md" })).getAllByRole("button");
    expect(screen.getByText("a.md", { selector: ".t-eyebrow__literal" })).toBeInTheDocument();
    expect(rows[0]).toHaveTextContent(/3333333.*Change 3.*deleted the file.*Ada/);
    expect(rows[1]).not.toHaveTextContent("docs/a.md");
    expect(rows[1]).toHaveAttribute("aria-current", "true");
    expect(within(rows[2]).getByTitle("a.md")).toBeInTheDocument();

    await userEvent.click(rows[1]);
    expect(onOpen).toHaveBeenCalledWith({
      entityId: "docs/a.md",
      name: "a.md",
      hash: version(2).hash,
      shortHash: "2222222",
    });
  });

  it.each<[string, HistoryEntity | null, EntityVersions, string | RegExp]>([
    ["no entity", null, THREE, "Open a file to see its versions."],
    ["a stream copy (HVW-FR-UKSE)", { ...FILE, inStream: true }, THREE, /copy of a work stream/],
    ["no version", FILE, versions(), /No version yet/],
    ["a cut list (HVW-FR-TGLP)", FILE, { ...THREE, truncated: true }, /newest 3 versions\. Older versions are not shown/],
    ["a walk with a limit (HVW-FR-TGLP)", FILE, { ...THREE, unread: true }, /only the newest commits of this branch/],
  ])("HVW-FR-01, HVW-FR-QWNB: says what it shows for %s", async (_name, entity, answer, words) => {
    list = async () => answer;
    render(<HistoryPanel entity={entity} />);
    expect(await screen.findByText(words)).toBeInTheDocument();
    if (entity === null || entity.inStream) expect(calls("list_versions_for_entity")).toEqual([]);
  });

  it("HVW-FR-QWNB: a failed read shows its reason, and Try again reads again", async () => {
    list = () => Promise.reject("not a git repository");
    render(<HistoryPanel entity={FILE} />);
    expect(await screen.findByRole("alert")).toHaveTextContent(/not a Git repository/);
    list = async () => THREE;
    await userEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByText("Change 3")).toBeInTheDocument();
  });

  it("HVW-FR-JMZC: a moved branch gives a new list, and the old one stays until then", async () => {
    render(<HistoryPanel entity={FILE} />);
    await screen.findByText("Change 3");
    let answer: (list: EntityVersions) => void = () => {};
    list = () => new Promise((resolve) => (answer = resolve));
    act(() => listeners.get(CHANGES_UPDATED)?.({ payload: { changeCount: 1 } }));
    expect(screen.getByText("Change 3")).toBeInTheDocument();
    await act(async () => answer(versions(version(4))));
    expect(await screen.findByText("Change 4")).toBeInTheDocument();
    expect(screen.queryByText("Change 3")).toBeNull();
  });
});

const TARGET = { entityId: "docs/a.md", name: "a.md", hash: version(2).hash, shortHash: "2222222" };

function renderView(
  onRestore: RestoreVersion = vi.fn(async () => null),
  target = TARGET,
  onOpenArtifact?: (artifact: OpenableArtifact) => void,
) {
  const sessions = new EditSessionStore();
  const flows = new FlowSessionStore();
  render(
    <VersionView target={target} sessions={sessions} flows={flows} onRestore={onRestore} onOpenArtifact={onOpenArtifact} />,
  );
  return { sessions, flows };
}

describe("the History detail tab", () => {
  it("HVW-FR-04, HVW-FR-WVHA, HVW-FR-DYOR: compares with the previous version, then with the one that is chosen", async () => {
    detail = (to) =>
      to === "current"
        ? text({ other: undefined, otherIsNewer: true, revisions: { old: "new line\n", new: "now\n", isBinary: false } })
        : to === "previous"
          ? text()
          : text({ other: version(3), otherIsNewer: true });
    renderView();
    expect(await screen.findByText("1111111 → 2222222")).toBeInTheDocument();
    const view = screen.getByTestId("history-view");
    expect(view).toHaveTextContent("new line");
    // Nothing on the surface takes text.
    expect(document.querySelector("[contenteditable=true]")).toBeNull();

    const compare = screen.getByRole("combobox", { name: "Compare with" });
    // The list of versions is a read of its own.
    await within(compare).findByRole("option", { name: "3333333 Change 3" });
    expect(within(compare).getAllByRole("option").map((o) => o.textContent)).toEqual([
      "Previous version",
      "Current file",
      "3333333 Change 3",
      "1111111 Change 1",
    ]);
    await userEvent.selectOptions(compare, "current");
    expect(await screen.findByText("2222222 → current file")).toBeInTheDocument();
    expect(view).toHaveTextContent("now");
    await userEvent.selectOptions(compare, version(3).hash);
    expect(await screen.findByText("2222222 → 3333333")).toBeInTheDocument();
  });

  it("HVW-FR-05, HVW-FR-LBQI: a Flow opens as a read-only plan with the references of the version", async () => {
    const file = (name: string): TreeNode => ({ id: name, name, path: name, nodeKind: "file", artifactType: "doc" });
    const tree: TreeNode = { id: "", name: "acme", path: "", nodeKind: "folder", children: [file("now.md")] };
    const answer = invoke.getMockImplementation()!;
    invoke.mockImplementation((cmd: string, args: { compareTo: string }) => {
      if (cmd === "open_artifact_by_id") return Promise.resolve({ key: "now.md", kind: "document" });
      return treeCommand(cmd, args, tree) ?? answer(cmd, args);
    });
    const onOpenArtifact = vi.fn();
    detail = () =>
      text({
        kind: "flow",
        body: JSON.stringify(
          plan([item("f1", "feature"), item("t1", "task", { parentId: "f1" })], [], {
            name: "Plan of May",
            references: ["gone.md", "held.md", "now.md"],
          }),
        ),
        references: ["gone.md", "held.md", "now.md"].map((id) => ({ id, present: id !== "gone.md" })),
      });
    renderView(undefined, TARGET, onOpenArtifact);
    const name = await screen.findByRole("textbox", { name: "Flow name" });
    expect(name).toHaveValue("Plan of May");
    expect(name).toBeDisabled();
    // The version did not hold the first one. The project does not hold the second one now.
    expect(await screen.findByTestId("flow-ref-unresolved")).toHaveTextContent("gone.md");
    expect(screen.getByText("held.md").closest("button")).toBeNull();
    await userEvent.click(await screen.findByRole("button", { name: /now\.md/ }));
    await waitFor(() => expect(onOpenArtifact).toHaveBeenCalledWith(expect.objectContaining({ id: "now.md" })));
    expect(screen.queryByRole("combobox", { name: "Compare with" })).toBeNull();

    // The view has a layout of its own, which no act writes to the project.
    await userEvent.click(screen.getByRole("button", { name: "Collapse F1" }));
    expect(await screen.findByRole("button", { name: "Expand F1" })).toBeInTheDocument();

    await userEvent.click(screen.getByRole("radio", { name: "Comparison" }));
    expect(screen.getByRole("combobox", { name: "Compare with" })).toBeInTheDocument();
    expect(screen.queryByTestId("flow-band")).toBeNull();
    expect(calls("save_delivery_layout")).toEqual([]);
    expect(calls("load_delivery_layout")).toEqual([]);
  });

  it("HVW-FR-ZKTM: a Flow that does not parse says why and keeps the comparison", async () => {
    detail = () => text({ kind: "flow", body: "no plan", references: [] });
    renderView();
    expect(await screen.findByText(/not a Flow that can be shown/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "Comparison" }));
    expect(screen.getByRole("combobox", { name: "Compare with" })).toBeInTheDocument();
  });

  it("HVW-FR-QWNB: a version that the branch does not hold is read again when the branch moves", async () => {
    detail = () => {
      throw "unknown_version";
    };
    renderView();
    expect(await screen.findByText("The present branch does not hold this version.")).toBeInTheDocument();
    detail = () => text();
    await waitFor(() => expect(listeners.has(CHANGES_UPDATED)).toBe(true));
    act(() => listeners.get(CHANGES_UPDATED)!({ payload: {} }));
    expect(await screen.findByText("1111111 → 2222222")).toBeInTheDocument();
  });

  const restoreButton = () => screen.findByRole("button", { name: "Restore this version…" });

  it("HVW-FR-06, HVW-FR-HCRA: only Restore in the confirmation restores, and the tab names the commit", async () => {
    const onRestore = vi.fn(async () => ({ commitId: "f".repeat(40), shortId: "fffffff" }));
    renderView(onRestore);
    const open = await restoreButton();
    await waitFor(() => expect(open).not.toHaveAttribute("aria-disabled"));

    await userEvent.click(open);
    const dialog = screen.getByRole("dialog", { name: "Restore version 2222222?" });
    expect(dialog).toHaveTextContent(/docs\/a\.md.*2222222.*one new commit on feature/);
    expect(within(dialog).getByRole("button", { name: "Cancel" })).toHaveFocus();
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(onRestore).not.toHaveBeenCalled();

    await userEvent.click(open);
    await userEvent.click(screen.getByRole("button", { name: "Restore" }));
    expect(onRestore).toHaveBeenCalledWith(TARGET);
    expect(await screen.findByRole("status")).toHaveTextContent("Restored in commit fffffff.");
  });

  it("HVW-FR-SPVG: a refused restore shows its reason", async () => {
    renderView(vi.fn(() => Promise.reject("uncommitted_changes")));
    const open = await restoreButton();
    await waitFor(() => expect(open).not.toHaveAttribute("aria-disabled"));
    await userEvent.click(open);
    await userEvent.click(screen.getByRole("button", { name: "Restore" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(/changes that are not committed/);
  });

  it("HVW-FR-XOFN: the version that the branch holds now cannot be restored", async () => {
    detail = () => text({ version: version(3) });
    renderView(undefined, { ...TARGET, hash: version(3).hash, shortHash: "3333333" });
    expect(await screen.findByText("The branch holds this content now.")).toBeInTheDocument();
    const open = await restoreButton();
    expect(open).toHaveAttribute("aria-disabled", "true");
    await userEvent.click(open);
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});

it.each([
  ["a deletion", version(2, { status: "deleted" }), THREE, false, /deleted the file/],
  ["the content of the branch", version(3), THREE, false, /holds this content now/],
  ["no branch", version(2), { ...THREE, branch: undefined }, false, /No branch/],
  ["an edit that is not saved", version(2), THREE, true, /not saved/],
])("HVW-FR-XOFN: %s blocks the restore", (_name, own, all, unsaved, words) => {
  expect(restoreBlock(own, all, unsaved)).toMatch(words);
  expect(restoreBlock(version(2), THREE, false)).toBeNull();
});
