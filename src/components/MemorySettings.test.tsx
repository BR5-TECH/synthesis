/** The memory sections of the Settings window (`MMU-memory-ui.md`). */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
  emit: vi.fn(async () => {}),
}));

import { resetLogBufferForTest } from "../logging";
import { GlobalSettings, Settings } from "../test/settingsHarness";
import { defaultAgentAnswer, MEMORY_OWNER, otherCommand } from "../test/invokeMocks";
import type { MemoryEntry, MemorySettings, RecalledEntry } from "../types";

const entry = (id: string, over: Partial<MemoryEntry> = {}): RecalledEntry => ({
  entry: {
    id,
    scope: "project",
    kind: "decision",
    title: `Title ${id}`,
    body: `Body ${id}`,
    status: "active",
    supersededBy: null,
    sources: [],
    discussionId: null,
    expiresAt: null,
    pinned: false,
    createdAt: "2026-12-20T10:00:00Z",
    updatedAt: "2026-12-20T10:00:00Z",
    confirmedAt: "2026-12-20T10:00:00Z",
    usedAt: "2026-12-20T10:00:00Z",
    tags: [],
    checkAt: null,
    people: [],
    writer: null,
    checks: [],
    imported: null,
    ...over,
  },
  trust: "none",
  checkDue: false,
  needsCheck: [],
});

let stored: RecalledEntry[] = [];
let settings: MemorySettings;
let refusal: string | null = null;
let identity: string | null = MEMORY_OWNER;
let calls: [string, Record<string, unknown>][] = [];

beforeEach(() => {
  resetLogBufferForTest();
  stored = [];
  settings = { enabled: true, review: true };
  refusal = null;
  identity = MEMORY_OWNER;
  calls = [];
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string, args: Record<string, unknown> = {}) => {
    if (cmd.includes("agent_memory")) calls.push([cmd, args]);
    switch (cmd) {
      case "load_default_agent":
        return defaultAgentAnswer(identity);
      case "list_agent_memory":
        return refusal === "memory_unavailable"
          ? Promise.reject(refusal)
          : Promise.resolve(
              stored.filter((e) => args.status === null || e.entry.status === args.status),
            );
      case "load_agent_memory_settings":
        return Promise.resolve(settings);
      case "save_agent_memory_settings":
        return Promise.resolve(args.settings);
      case "save_agent_memory_entry":
        return refusal ? Promise.reject(refusal) : Promise.resolve(stored[0]?.entry);
      case "pin_agent_memory_entry":
      case "erase_agent_memory":
        return Promise.resolve(null);
      default:
        return otherCommand(cmd);
    }
  });
});
afterEach(cleanup);

const called = (cmd: string) => calls.filter(([name]) => name === cmd).map(([, args]) => args);

const lastCall = (cmd: string) => called(cmd).slice(-1)[0];

const openProject = (item = "") =>
  render(
    <Settings
      contentRoot="/p"
      lineEndings="lf"
      onSelectLineEndings={() => {}}
      sectionRequest={{ section: `project/memory${item}`, nonce: 1 }}
      memoryEntryRequest={item ? { entryId: item.slice(1), nonce: 1 } : null}
    />,
  );

describe("the memory sections", () => {
  it("MMU-FR-FFHM, MMU-FR-ITIE: a row shows the entry, and says which source changed", async () => {
    stored = [
      {
        ...entry("a", { discussionId: "d1", expiresAt: "2027-01-31T23:59:59Z", pinned: true }),
        needsCheck: [
          { kind: "file", ref: "docs/a.md", state: "changed" },
          { kind: "hld_feature", ref: "FA-1", state: "gone" },
        ],
      },
    ];
    openProject();
    const row = await screen.findByTestId("memory-row");
    for (const text of ["Decision", "Title a", "Body a", "from a discussion", "true until"]) {
      expect(row).toHaveTextContent(text);
    }
    expect(row).toHaveTextContent("Source changed: docs/a.md");
    expect(row).toHaveTextContent("Source is gone: FA-1");
    expect(within(row).getByRole("button", { name: "Pin Title a" })).toHaveAttribute(
      "aria-pressed",
      "true",
    );
    expect(called("list_agent_memory")[0]).toEqual({
      owner: MEMORY_OWNER, scope: "project",
      status: "active",
      query: "",
    });
  });

  it("MMU-FR-FFHM: the search and the status go to the backend", async () => {
    openProject();
    await screen.findByTestId("memory-empty");
    await userEvent.type(screen.getByRole("searchbox", { name: "Search the memory" }), "pay");
    await userEvent.selectOptions(screen.getByRole("combobox", { name: "Status" }), "All");
    await waitFor(() =>
      expect(called("list_agent_memory")).toContainEqual({
        owner: MEMORY_OWNER, scope: "project",
        status: null,
        query: "pay",
      }),
    );
    expect(await screen.findByText("No entry matches.")).toBeInTheDocument();
  });

  it("MMU-FR-NIAJ, MMU-FR-ZNDB: a refused entry shows why, and its text stays", async () => {
    refusal = "memory_secret";
    openProject();
    await userEvent.click(await screen.findByRole("button", { name: "Add" }));
    const form = screen.getByRole("form", { name: "New entry" });
    await userEvent.type(within(form).getByRole("textbox", { name: "Title" }), "Key");
    await userEvent.type(within(form).getByRole("textbox", { name: "Text" }), "It is secret");
    await userEvent.click(within(form).getByRole("button", { name: "Save" }));
    expect(await within(form).findByRole("alert")).toHaveTextContent("Memory never keeps one");
    expect(within(form).getByRole("textbox", { name: "Text" })).toHaveValue("It is secret");
    refusal = null;
    await userEvent.click(within(form).getByRole("button", { name: "Save" }));
    await waitFor(() => expect(screen.queryByRole("form")).toBeNull());
    expect(screen.getByRole("button", { name: "Add" })).toHaveFocus();
    expect(lastCall("save_agent_memory_entry")).toEqual({
      owner: MEMORY_OWNER, scope: "project",
      id: null,
      draft: { kind: "decision", title: "Key", body: "It is secret", expiresAt: null, tags: [], checkAt: null },
    });
  });

  it("MMU-FR-NIAJ: an entry is edited in place and pinned", async () => {
    // What the form does not show stays as it is.
    const kept = { tags: ["export"], checkAt: "2027-01-31T00:00:00Z" };
    stored = [entry("a", kept)];
    openProject();
    await userEvent.click(await screen.findByRole("button", { name: "Pin Title a" }));
    await waitFor(() =>
      expect(called("pin_agent_memory_entry")).toEqual([{ owner: MEMORY_OWNER, scope: "project", id: "a", pinned: true }]),
    );
    await userEvent.click(screen.getByRole("button", { name: "Edit Title a" }));
    const form = screen.getByRole("form", { name: "Edit Title a" });
    await userEvent.type(within(form).getByRole("textbox", { name: "Text" }), " more");
    await userEvent.click(within(form).getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(called("save_agent_memory_entry")).toEqual([
        {
          owner: MEMORY_OWNER, scope: "project",
          id: "a",
          draft: { kind: "decision", title: "Title a", body: "Body a more", expiresAt: null, ...kept },
        },
      ]),
    );
  });

  it("MMU-FR-MLWU: an erase asks first, and Keep and Escape erase nothing", async () => {
    stored = [entry("a"), entry("b"), entry("c", { status: "superseded" })];
    openProject();
    await userEvent.click(await screen.findByRole("button", { name: "Erase Title a" }));
    const one = screen.getByRole("group", { name: /can not be undone/ });
    // Below the pointer of the first click, so a double click erases nothing.
    expect(within(one).getAllByRole("button").slice(-1)[0]).toHaveTextContent("Keep");
    await userEvent.click(screen.getByRole("button", { name: "Keep" }));
    const asker = screen.getByRole("button", { name: "Erase Title a" });
    expect(asker).toHaveFocus();
    await userEvent.keyboard("{Enter}{Escape}");
    expect(screen.queryByRole("group", { name: /can not be undone/ })).toBeNull();
    expect(called("erase_agent_memory")).toEqual([]);
    await userEvent.click(screen.getByRole("button", { name: "Erase Title a" }));
    await userEvent.click(screen.getByRole("button", { name: "Erase" }));
    await waitFor(() =>
      expect(called("erase_agent_memory")).toEqual([{ owner: MEMORY_OWNER, scope: "project", id: "a" }]),
    );
    await userEvent.click(screen.getByRole("button", { name: "Erase all" }));
    const question = screen.getByRole("group", { name: /all 3 entries, also the replaced and forgotten ones, and the record/ });
    await userEvent.click(within(question).getByRole("button", { name: "Erase all" }));
    await waitFor(() =>
      expect(lastCall("erase_agent_memory")).toEqual({ owner: MEMORY_OWNER, scope: "project", id: null }),
    );
  });

  it("MMU-FR-PSDP: a memory line shows its entry, whatever status it has", async () => {
    stored = [entry("a"), entry("b", { status: "superseded" })];
    openProject(":b");
    await waitFor(() => expect(screen.getAllByTestId("memory-row")[1]).toHaveFocus());
    expect(called("list_agent_memory")[0]).toMatchObject({ status: null });
  });

  it("MMU-FR-QZOZ, MMU-FR-ZNDB: an empty memory explains itself, and one that can not be read says why", async () => {
    openProject();
    expect(await screen.findByTestId("memory-empty")).toHaveTextContent("stay on this computer");
    // MMU-FR-MLWU: the record of recent work can stand with no entry.
    await userEvent.click(screen.getByRole("button", { name: "Erase all" }));
    expect(
      screen.getByRole("group", { name: "Erase the record of recent work? This can not be undone." }),
    ).toBeInTheDocument();
    cleanup();
    refusal = "memory_unavailable";
    openProject();
    expect(await screen.findByTestId("memory-error")).toHaveTextContent("can not be read");
    expect(screen.queryByTestId("memory-empty")).toBeNull();
  });

  it("MMU-FR-HUZG, MMU-FR-ZNDB: with no identity, no memory is read", async () => {
    identity = null;
    openProject();
    expect(await screen.findByTestId("memory-error")).toHaveTextContent("can not be read");
    expect(called("list_agent_memory")).toEqual([]);
  });

  it("MMU-FR-CNEW: the review switch follows the memory switch", async () => {
    render(<GlobalSettings sectionRequest={{ section: "global/memory", nonce: 1 }} />);
    const remember = await screen.findByRole("checkbox", { name: "Gerald remembers" });
    const review = screen.getByRole("checkbox", { name: "Gerald learns while nobody works with him" });
    await waitFor(() => expect(remember).toBeEnabled());
    expect(review).toBeChecked();
    await userEvent.click(remember);
    expect(review).toBeDisabled();
    expect(review).not.toBeChecked();
    expect(called("save_agent_memory_settings")).toEqual([
      { settings: { enabled: false, review: true } },
    ]);
  });
});
