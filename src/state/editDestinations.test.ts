import { beforeEach, describe, expect, it, vi } from "vitest";

import { acceptAtDestination, destinationWords, resetEditDestinationsForTest, settleDestination } from "./editDestinations";
import { currentEditRedirectRequest, settleDestinationRequest } from "./editRedirectRequests";
import { currentMainBranchWrite, resetMainBranchWriteForTest, settleMainBranchWrite, WRITE_CANCELLED } from "./mainBranchWrite";
import { resetLogBufferForTest } from "../logging";
import { AT_START, MAIN_WORKTREE, ON_MAIN, ON_WORK, placesOf, STREAM, TASK, WORKTREE } from "../test/editDestinationFixtures";
import { otherCommand } from "../test/invokeMocks";
import { mainGuard, scriptedReads, type ScriptedReads } from "../test/mainBranchWriteFixtures";
import type { DestinationOption, EditDestinations } from "../types";

const answer = vi.hoisted(() => ({ places: null as unknown }));
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string) =>
    cmd === "get_edit_destinations" ? (answer.places === null ? Promise.reject("io_error") : Promise.resolve(answer.places)) : otherCommand(cmd),
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const EDITS = { proposalId: "p1", fileName: "HLD.md", count: 2 };
let reads: ScriptedReads;

beforeEach(() => {
  resetLogBufferForTest();
  resetMainBranchWriteForTest();
  resetEditDestinationsForTest();
  answer.places = null;
});

/** A guard that knows `main` alone as a main branch. */
function guarded(branch: string | null): void {
  reads = scriptedReads(mainGuard({ branch: branch ?? "none", isMain: branch === "main", isDefault: branch === "main" }));
}
const given = (places: EditDestinations | null) => void (answer.places = places);
const asks = () => currentEditRedirectRequest()?.form === "proposal";

describe("where an accept goes (PCR-prompt-change-review.md)", () => {
  it.each<[string, DestinationOption, boolean]>([
    ["the branch of a task", TASK, false],
    ["a stream", STREAM, false],
    ["the start of a task", AT_START, false],
    ["another worktree", WORKTREE, false],
    ["the active branch, no main branch", ON_WORK, false],
    ["the active branch, main", ON_MAIN, true],
    ["another worktree on main", MAIN_WORKTREE, true],
  ])("PCR-FR-FGZQ, MBW-FR-FNDJ, MBW-FR-DBGA, EDR-FR-TJPV: %s", async (_name, place, confirms) => {
    guarded(place.branch);
    given(placesOf(place));
    const invoke = vi.fn(async () => "accepted");
    const result = acceptAtDestination(EDITS, invoke);
    if (confirms) {
      await vi.waitFor(() => expect(currentMainBranchWrite()).not.toBeNull());
      expect(invoke).not.toHaveBeenCalled();
      settleMainBranchWrite(true);
    }
    expect(await result).toBe("accepted");
    expect(invoke.mock.calls).toEqual([[place.destination]]);
    expect(asks()).toBe(false);
    // MBW-FR-FNDJ: a stream and a start of a task read no guard at all.
    if (place.destination.kind === "stream" || place.destination.kind === "task_start") expect(reads.reads).toEqual([]);
  });

  it("PCR-FR-FGZQ: with no place the dialog opens first, a cancel accepts nothing, and an answer goes on", async () => {
    guarded(null);
    given(placesOf(null));
    const invoke = vi.fn(async () => "accepted");
    const cancelled = acceptAtDestination(EDITS, invoke);
    await vi.waitFor(() => expect(asks()).toBe(true));
    settleDestinationRequest(null);
    expect(await cancelled).toBe(WRITE_CANCELLED);
    expect(invoke).not.toHaveBeenCalled();

    const accepted = acceptAtDestination(EDITS, invoke);
    await vi.waitFor(() => expect(asks()).toBe(true));
    expect(currentEditRedirectRequest()?.request).toMatchObject({ ...EDITS, then: "accept" });
    settleDestinationRequest(STREAM);
    expect(await accepted).toBe("accepted");
    expect(invoke.mock.calls).toEqual([[STREAM.destination]]);
  });

  it.each([
    ["destination_missing", true],
    ["unknown_destination", true],
    // With no reading, the backend looks for the place itself.
    ["destination_required", false],
  ])("PCR-FR-FGZQ, EDN-FR-TSRK, EDN-FR-FWKY: %s at the click asks again, and another refusal reaches the surface", async (code, isRead) => {
    guarded(null);
    given(isRead ? placesOf(TASK) : null);
    const first = isRead ? TASK.destination : undefined;
    const invoke = vi.fn(async (at: unknown) => (at === first ? Promise.reject(code) : "accepted"));
    const accepted = acceptAtDestination(EDITS, invoke);
    await vi.waitFor(() => expect(asks()).toBe(true));
    settleDestinationRequest(STREAM);
    expect(await accepted).toBe("accepted");
    await expect(acceptAtDestination(EDITS, () => Promise.reject("anchor_lost"))).rejects.toBe("anchor_lost");
  });

  it("PCR-FR-FGZQ: with no reading the backend finds the place", async () => {
    guarded(null);
    const invoke = vi.fn(async () => "accepted");
    expect(await acceptAtDestination(EDITS, invoke)).toBe("accepted");
    expect(invoke.mock.calls).toEqual([[undefined]]);
  });

  it("INB-FR-BSWG: the place of a row is settled with the confirmation of main, and a cancel says no", async () => {
    guarded("main");
    given(placesOf(TASK));
    expect(await settleDestination(EDITS)).toBe(true);
    resetEditDestinationsForTest();
    given(placesOf(ON_MAIN));
    const settled = settleDestination(EDITS);
    await vi.waitFor(() => expect(currentMainBranchWrite()).not.toBeNull());
    settleMainBranchWrite(false);
    expect(await settled).toBe(false);
  });
});

it.each<[DestinationOption, string]>([
  [TASK, "Goes to the branch of Card form"],
  [STREAM, "Goes to the stream docs-pass"],
  [WORKTREE, "Goes to the worktree hld-update"],
  [ON_MAIN, "Goes to main"],
  [AT_START, "Goes in with Refund API, when it starts"],
])("PCR-FR-KDGK: the line names the place, row %#", (place, words) => {
  const { lead, name, tail } = destinationWords(place);
  expect(`${lead} ${name}${tail}`).toBe(words);
});
