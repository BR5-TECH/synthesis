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
import type { Actor, ImportConcept, MemoryEntry, MemorySettings, RecalledEntry } from "../types";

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
  checked: null,
  checkDue: false,
  needsCheck: [],
});

let stored: RecalledEntry[] = [];
let settings: MemorySettings;
let refusal: string | null = null;
let identity: string | null = MEMORY_OWNER;
let me: { kind: string; login: string; accountId?: string };
let answers: Record<string, () => Promise<unknown>> = {};
let calls: [string, Record<string, unknown>][] = [];

beforeEach(() => {
  resetLogBufferForTest();
  stored = [];
  settings = { enabled: true, review: true };
  refusal = null;
  identity = MEMORY_OWNER;
  me = { kind: "human", login: "ann", accountId: "github.com/1" };
  answers = {};
  calls = [];
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string, args: Record<string, unknown> = {}) => {
    if (cmd.includes("agent_memory")) calls.push([cmd, args]);
    if (answers[cmd]) return answers[cmd]();
    switch (cmd) {
      case "resolve_comment_author_identity":
        return Promise.resolve(me);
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
    for (const text of ["Decision", "Title a", "Body a", "It comes from a discussion", "True until"]) {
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

  const at = (day: string) => `2026-12-${day}T10:00:00Z`;
  const ann: Actor = { kind: "person", id: "github.com/1", name: "ann" };
  const ben: Actor = { kind: "person", id: "github.com/2", name: "ben" };
  const gerald: Actor = { kind: "agent", id: MEMORY_OWNER, name: "Gerald" };
  const facts = (row: HTMLElement) => row.querySelector(".mem-row__facts")?.textContent;
  const day = (date: string) => new Date(at(date)).toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" });

  // The words come from what the backend gives: the people, the writer, and the check that counts.
  it.each<[string, Partial<MemoryEntry>, Partial<RecalledEntry>, string]>([
    [
      "people of a decision",
      { people: [{ actor: ann, at: at("20") }, { actor: ben, at: at("21") }], writer: { actor: gerald, at: at("21") } },
      { checked: { actor: ann, at: at("22") } },
      `Decided by you and ben on ${day("21")}. Saved by Gerald. Checked by you on ${day("22")}.`,
    ],
    [
      "nobody recorded",
      { writer: { actor: null, at: at("20") } },
      {},
      `Decided by: not recorded. Saved by not recorded on ${day("20")}. Not checked.`,
    ],
    [
      "a page",
      { kind: "fact", sources: [{ kind: "url", ref: "https://docs.github.com/a" }], writer: { actor: gerald, at: at("20") } },
      {},
      `From docs.github.com. Saved by Gerald on ${day("20")}. Not checked.`,
    ],
    [
      "written by hand",
      { writer: { actor: ann, at: at("20") } },
      { checked: { actor: ann, at: at("20") } },
      `Saved by you on ${day("20")}. Checked by you on ${day("20")}.`,
    ],
    [
      "my account with an earlier login",
      { people: [{ actor: { ...ann, name: "ann-old" }, at: at("20") }], writer: { actor: gerald, at: at("20") } },
      {},
      `Decided by you on ${day("20")}. Saved by Gerald. Not checked.`,
    ],
    [
      "another account with my login",
      { people: [{ actor: { ...ben, name: "ann" }, at: at("20") }], writer: { actor: gerald, at: at("20") } },
      {},
      `Decided by ann on ${day("20")}. Saved by Gerald. Not checked.`,
    ],
    [
      "an import that I checked here",
      { imported: { by: ben, at: at("22"), importId: "i" }, writer: { actor: { ...ben, claimed: true }, at: at("01") } },
      { checked: { actor: ann, at: at("23") } },
      `From an import by ben on ${day("22")}. Checked by you on ${day("23")}.`,
    ],
    [
      "an import that claims to be of me",
      {
        people: [{ actor: { ...ann, claimed: true }, at: at("01") }],
        writer: { actor: { ...ann, claimed: true }, at: at("01") },
        imported: { by: ben, at: at("22"), importId: "i" },
      },
      {},
      `From an import by ben on ${day("22")}. The file names ann as its source. Not checked.`,
    ],
  ])("MMU-FR-HESF, MMU-FR-GFME, MMU-FR-NKTV: a row names who stands behind it: %s", async (_name, over, recalled, words) => {
    stored = [{ ...entry("a", over), ...recalled }];
    openProject();
    const row = await screen.findByTestId("memory-row");
    await waitFor(() => expect(facts(row)).toBe(words));
  });

  it("MMU-FR-TTMD, MMU-FR-EANL: Confirm stands where my check is missing or a date came", async () => {
    const mine = { trust: "person" as const, checked: { actor: ann, at: at("22") } };
    stored = [
      entry("a"),
      { ...entry("b"), ...mine },
      { ...entry("c", { checkAt: "2026-12-28T00:00:00Z", tags: ["github"] }), ...mine, checkDue: true },
      entry("d", { status: "retired" }),
    ];
    openProject();
    await screen.findByRole("button", { name: "Confirm Title a" });
    await waitFor(() => expect(screen.queryByRole("button", { name: "Confirm Title b" })).toBeNull());
    expect(screen.queryByRole("button", { name: "Confirm Title d" })).toBeNull();
    const due = screen.getAllByTestId("memory-row")[2];
    expect(due).toHaveTextContent("Check this again");
    expect(due).toHaveTextContent("github");
    await userEvent.click(within(due).getByRole("button", { name: "Confirm Title c" }));
    await waitFor(() =>
      expect(called("confirm_agent_memory_entry")).toEqual([{ owner: MEMORY_OWNER, scope: "project", id: "c" }]),
    );
    expect(due).toHaveFocus();
  });

  it("MMU-FR-DNFB: with no token, the section says that nobody is named", async () => {
    stored = [entry("a", { writer: { actor: ann, at: at("20") } })];
    openProject();
    // The person is known from here on.
    await waitFor(() => expect(screen.getByTestId("memory-row")).toHaveTextContent("Saved by you"));
    expect(screen.queryByTestId("memory-no-github")).toBeNull();
    cleanup();
    me = { kind: "human", login: "" };
    openProject();
    expect(await screen.findByTestId("memory-no-github")).toHaveTextContent("until GitHub is connected");
    expect(screen.getByRole("button", { name: "Connect GitHub" })).toBeInTheDocument();
  });

  it("MMU-FR-MMEF, MMU-FR-BRWB, MMU-FR-MHPD: an export asks for a place, keeps the choices after a failure, and names the file", async () => {
    stored = [entry("a"), entry("b"), entry("c", { status: "retired" })];
    answers.browse_for_save_path = () => Promise.resolve({ selected: { path: "/out/memory" } });
    answers.export_agent_memory = () => Promise.reject("write_failed");
    openProject();
    const opener = await screen.findByRole("button", { name: "Export…" });
    await waitFor(() => expect(opener).toBeEnabled());
    await userEvent.click(opener);
    const dialog = screen.getByRole("dialog", { name: "Export project memory" });
    expect(await within(dialog).findByText(/with 2 entries/)).toBeInTheDocument();
    expect(dialog).toHaveTextContent("names and GitHub account numbers of people");
    const others = within(dialog).getByRole("checkbox", { name: /replaced and forgotten entries/ });
    expect(others).not.toBeChecked();
    expect(within(dialog).getByRole("button", { name: "Export" })).toBeDisabled();
    await userEvent.click(others);
    await userEvent.click(within(dialog).getByRole("button", { name: "Choose…" }));
    await within(dialog).findByText("/out/memory.zip");
    await userEvent.click(within(dialog).getByRole("button", { name: "Export" }));
    expect(await within(dialog).findByText("The file can not be written there.")).toBeInTheDocument();
    expect(others).toBeChecked();
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Export" })).toHaveFocus());
    answers.export_agent_memory = () => Promise.resolve({ path: "/out/memory.zip", count: 3 });
    await userEvent.click(within(dialog).getByRole("button", { name: "Export" }));
    expect(await screen.findByText("3 entries were written to memory.zip.")).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(lastCall("export_agent_memory")).toEqual({
      owner: MEMORY_OWNER, scope: "project", includeInactive: true, destination: "/out/memory.zip",
    });
    await userEvent.click(opener);
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(opener).toHaveFocus();
  });

  const concept = (path: string, over: Partial<ImportConcept> = {}): ImportConcept => ({
    path, title: `Title ${path}`, body: `Body ${path}`, kind: "fact", type: "Fact", outcome: "new", reason: null,
    similarTo: [], rule: false, people: [], writer: null, keysLeftOut: false, ...over,
  });

  it("MMU-FR-KTYW, MMU-FR-CHET, MMU-FR-OFTM, MMU-FR-YCIA, MMU-FR-BBCO: an import shows its groups, sends what is selected, and is undone", async () => {
    answers.browse_for_file = () => Promise.resolve({ selected: { path: "/in/team.zip" } });
    answers.preview_agent_memory_import = () =>
      Promise.resolve({
        title: null, okfVersion: "0.3", digest: "d1",
        concepts: [
          concept("a", { type: "Metric", people: [{ actor: { ...ben, claimed: true }, at: at("01") }] }),
          concept("b", { outcome: "similar", similarTo: ["Card vault"] }),
          concept("c", { outcome: "newer", similarTo: ["Releases"] }),
          concept("d", { kind: "practice", type: "Practice", rule: true }),
          concept("e", { outcome: "skipped", reason: "too_long" }),
          concept("f", { outcome: "unchanged" }),
        ],
      });
    answers.import_agent_memory = () => Promise.resolve({ importId: "i1", added: 2, updated: 1, leftOut: 1 });
    answers.undo_agent_memory_import = () => Promise.resolve({ undone: 2, stayed: 1 });
    openProject();
    const opener = await screen.findByRole("button", { name: "Import…" });
    await waitFor(() => expect(opener).toBeEnabled());
    await userEvent.click(opener);
    await userEvent.click(screen.getByRole("button", { name: "Choose file…" }));
    const group = (name: string) => screen.findByRole("region", { name });
    const added = await group("New");
    expect(added).toHaveTextContent("Fact with the type Metric, by ben");
    expect(added).toHaveTextContent("Body a");
    expect(added).toHaveTextContent("Similar to “Card vault”");
    expect(within(added).getAllByRole("checkbox").every((box) => (box as HTMLInputElement).checked)).toBe(true);
    expect(await group("Updates an entry here")).toHaveTextContent("Newer than the text of “Releases”");
    // The focus is on a stop of the dialog, so that Tab stays in it.
    expect(within(added).getByRole("checkbox", { name: /Title a/ })).toHaveFocus();
    const rules = await group("Rules for Gerald");
    expect(rules).toHaveTextContent("follows these as instructions");
    expect(within(rules).getByRole("checkbox")).not.toBeChecked();
    const left = await group("Left out");
    expect(left).toHaveTextContent("longer than 1,000 characters");
    expect(left).toHaveTextContent("It is here already");
    expect(within(left).queryByRole("checkbox")).toBeNull();
    expect(screen.getByRole("dialog")).toHaveTextContent("add their folder in Documents");
    expect(called("import_agent_memory")).toEqual([]);

    await userEvent.click(within(added).getByRole("checkbox", { name: /Title b/ }));
    await userEvent.click(within(rules).getByRole("checkbox"));
    const go = screen.getByRole("button", { name: "Import 3 entries" });
    const works = answers.import_agent_memory;
    answers.import_agent_memory = () => Promise.reject("bundle_changed");
    await userEvent.click(go);
    const refused = await screen.findByText(/The file changed after you looked at it/);
    expect(refused.closest(".modal__body")).toBeNull();
    await waitFor(() => expect(go).toHaveFocus());
    answers.import_agent_memory = works;
    await userEvent.click(go);
    const done = await screen.findByTestId("memory-imported");
    expect(done).toHaveTextContent("2 entries added, 1 updated, 1 left out, because the memory changed.");
    expect(lastCall("import_agent_memory")).toEqual({
      owner: MEMORY_OWNER, scope: "project", path: "/in/team.zip", digest: "d1",
      selected: [
        { path: "a", outcome: "new" },
        { path: "c", outcome: "newer" },
        { path: "d", outcome: "new" },
      ],
    });
    await userEvent.click(within(done).getByRole("button", { name: "Undo import" }));
    await waitFor(() => expect(done).toHaveTextContent("1 entry stayed, because of a later change"));
    expect(within(done).queryByRole("button")).toBeNull();
    expect(done).toHaveFocus();
  });

  it("MMU-FR-KTYW, MMU-FR-BBCO: nothing selected imports nothing, and a file that can not be read says why", async () => {
    answers.browse_for_file = () => Promise.resolve({ selected: { path: "/in/x.zip" } });
    answers.browse_for_folder = () => Promise.resolve({ selected: { path: "/in/notes" } });
    answers.preview_agent_memory_import = () => Promise.reject("bundle_empty");
    openProject();
    const opener = await screen.findByRole("button", { name: "Import…" });
    await waitFor(() => expect(opener).toBeEnabled());
    await userEvent.click(opener);
    await userEvent.click(screen.getByRole("button", { name: "Choose file…" }));
    expect(await screen.findByText("There is no entry in it.")).toBeInTheDocument();
    answers.preview_agent_memory_import = () =>
      Promise.resolve({ title: null, okfVersion: null, digest: "d", concepts: [concept("d", { kind: "preference", rule: true })] });
    await userEvent.click(screen.getByRole("button", { name: "Choose folder…" }));
    expect(await screen.findByRole("button", { name: "Import 0 entries" })).toBeDisabled();
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(opener).toHaveFocus();
  });
});
