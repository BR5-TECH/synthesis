/** What is known of an answer (`MMU-memory-ui.md`, `DDS-draft-discussion.md`). */
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invokeMock(...args) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}), emit: vi.fn(async () => {}) }));

import { resetLogBufferForTest } from "../../logging";
import { MEMORY_OWNER, otherCommand } from "../../test/invokeMocks";
import type { AnswerFacts, Comment } from "../../types";
import { usageWords, useAnswerFacts } from "./AnswerFacts";

const entry = (id: string, scope: string, status = "active") => ({
  entry: { id, scope, kind: "practice", title: `Title ${id}`, body: `Text ${id}.`, status },
  needsCheck: [],
});
let refusal: string | null = null;

beforeEach(() => {
  resetLogBufferForTest();
  refusal = null;
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string, args: { scope?: string } = {}) => {
    if (cmd === "list_agent_memory") return Promise.resolve(args.scope === "author" ? [entry("a", "author")] : [entry("p", "project"), entry("old", "project", "retired")]);
    if (cmd === "retire_agent_memory_entry") return refusal ? Promise.reject(refusal) : Promise.resolve(entry("a", "author", "retired").entry);
    if (cmd === "open_settings_window") return Promise.resolve(null);
    return otherCommand(cmd);
  });
});
afterEach(cleanup);

function Host({ facts }: { facts: AnswerFacts[] }) {
  const { controls, panel } = useAnswerFacts(facts.map((f, at) => ({ id: String(at), facts: f }) as Comment));
  return (
    <>
      {controls}
      {panel}
    </>
  );
}
const called = (cmd: string) => invokeMock.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1]);

it("MMU-FR-XWVQ, MMU-FR-TMNT: an answer opens the entries that it used, and the author can edit and forget one", async () => {
  render(<Host facts={[{ usedMemory: ["a", "old"] }, { usedMemory: ["a", "gone"] }]} />);
  expect(called("list_agent_memory")).toEqual([]);
  await userEvent.click(screen.getByRole("button", { name: "Used 3 memories" }));
  await screen.findByText("Text a.");
  const rows = within(screen.getByRole("list")).getAllByRole("listitem");
  expect(rows[0]).toHaveTextContent("PracticeTitle aText a.EditForget");
  expect(rows[1]).toHaveTextContent("Gerald does not use it any more.");
  expect(rows[2]).toHaveTextContent("This entry is not in the memory any more.");
  await userEvent.click(within(rows[0]).getByRole("button", { name: "Edit Title a" }));
  expect(called("open_settings_window")).toHaveLength(1);
  refusal = "memory_unavailable";
  await userEvent.click(within(rows[0]).getByRole("button", { name: "Forget Title a" }));
  expect(await within(rows[0]).findByRole("alert")).toHaveTextContent("can not be read");
  refusal = null;
  await userEvent.click(within(rows[0]).getByRole("button", { name: "Forget Title a" }));
  await waitFor(() => expect(rows[0]).toHaveTextContent("Gerald does not use it any more."));
  expect(called("retire_agent_memory_entry").pop()).toEqual({ owner: MEMORY_OWNER, scope: "author", id: "a" });
});

it("DDS-FR-CPHW: More tells the tokens, and an answer with no counts has no controls", async () => {
  const usage = { input: 36_900, cachedInput: 35_800, output: 412 };
  const { rerender } = render(<Host facts={[{ usage }]} />);
  await userEvent.click(screen.getByRole("button", { name: "More about this answer" }));
  expect(screen.getByRole("status")).toHaveTextContent("Read 36,900 tokens, 97% from the cache. Wrote 412.");
  await userEvent.keyboard("{Escape}");
  expect(screen.queryByRole("status")).toBeNull();
  expect(usageWords([usage, { input: 0, cachedInput: 0, output: 8 }])).toBe("Read 36,900 tokens, 97% from the cache. Wrote 420.");
  expect(usageWords([{ input: 0, cachedInput: 0, output: 0 }])).toContain("0% from the cache");
  rerender(<Host facts={[{}, { usedMemory: [], usage: null }]} />);
  expect(screen.queryByRole("button")).toBeNull();
});
