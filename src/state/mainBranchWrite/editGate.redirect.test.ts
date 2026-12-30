import { beforeEach, describe, expect, it, vi } from "vitest";

import {
  currentMainBranchWrite,
  holdEdit,
  isEditGateReading,
  isEditHeld,
  primeEditGate,
  rememberConfirmation,
  setRedirectApplier,
  settleMainBranchWrite,
} from ".";
import { setEditRedirectForTest } from "../editRedirect";
import {
  currentEditRedirectRequest,
  settleEditRedirectRequest,
} from "../editRedirectRequests";
import { mainGuard, scriptedReads } from "../../test/mainBranchWriteFixtures";
import { otherCommand } from "../../test/invokeMocks";
import { resetLogBufferForTest } from "../../logging";
import type { EditRedirect } from "../../types";

const calls = vi.hoisted(() => [] as Array<[string, unknown]>);
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => {
    calls.push([cmd, args]);
    if (cmd === "set_edit_redirect") return Promise.resolve({ kind: "direct" });
    return otherCommand(cmd);
  },
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const STREAM: EditRedirect = {
  kind: "stream",
  streamId: "s1",
  streamName: "docs-pass",
  streamBranch: "synthesis-work/stream/docs-pass",
};

const typedRequest = () => {
  const open = currentEditRedirectRequest();
  return open?.form === "typed" ? open.request : null;
};

async function primed(streamId?: string, redirectable = true) {
  primeEditGate({ key: "specs/a.md", redirectable, streamId });
  await vi.waitFor(() => expect(isEditGateReading()).toBe(false));
}

beforeEach(() => {
  calls.length = 0;
  resetLogBufferForTest();
  scriptedReads(mainGuard());
  setEditRedirectForTest(null);
});

describe("the choice before the confirmation (EDR-FR-JZVG, MBW-FR-NKWT)", () => {
  it("EDR-FR-JZVG: the first change of a file on a main branch with no choice shows the choice dialog, and not the confirmation", async () => {
    await primed();
    expect(isEditHeld()).toBe(true);
    expect(holdEdit()).toBe(true);
    expect(typedRequest()?.branch).toBe("main");
    expect(typedRequest()?.fileName).toBe("a.md");
    expect(currentMainBranchWrite()).toBeNull();
  });

  it("EDR-FR-WXQE: a surface that is not redirectable shows the confirmation alone", async () => {
    await primed(undefined, false);
    expect(holdEdit()).toBe(true);
    expect(currentEditRedirectRequest()).toBeNull();
    expect(currentMainBranchWrite()).not.toBeNull();
  });

  it("EDR-FR-YEHB: a cancel records no choice, and the next change asks again", async () => {
    await primed();
    holdEdit();
    const first = typedRequest()?.id;
    settleEditRedirectRequest(null);
    await vi.waitFor(() => {
      expect(holdEdit()).toBe(true);
      expect(typedRequest()?.id).not.toBe(first);
    });
    expect(calls.filter(([c]) => c === "set_edit_redirect")).toEqual([]);
    settleEditRedirectRequest(null);
  });

  it("EDR-FR-PUCS: a stream choice hands the file to the shell and shows no confirmation", async () => {
    const applied = vi.fn();
    setRedirectApplier(applied);
    await primed();
    holdEdit();
    settleEditRedirectRequest({ kind: "stream", redirect: STREAM });
    await vi.waitFor(() => expect(applied).toHaveBeenCalledWith(STREAM, "specs/a.md", "main"));
    expect(currentMainBranchWrite()).toBeNull();
  });

  it("EDR-FR-RAFI: while a stream choice holds, the first change in another file follows it and shows no dialog", async () => {
    const applied = vi.fn();
    setRedirectApplier(applied);
    setEditRedirectForTest(STREAM);
    await primed();
    expect(holdEdit()).toBe(true);
    await vi.waitFor(() => expect(applied).toHaveBeenCalledWith(STREAM, "specs/a.md", "main"));
    expect(currentEditRedirectRequest()).toBeNull();
    expect(currentMainBranchWrite()).toBeNull();
  });

  it("EDR-FR-DNJO: a tab of a stream is never held and shows no confirmation", async () => {
    await primed("s1");
    expect(isEditHeld()).toBe(false);
    expect(holdEdit()).toBe(false);
    expect(currentMainBranchWrite()).toBeNull();
    expect(currentEditRedirectRequest()).toBeNull();
  });

  it("EDR-FR-MZNT: a direct write shows the confirmation, and a confirm records the choice", async () => {
    await primed();
    holdEdit();
    settleEditRedirectRequest({ kind: "direct" });
    await vi.waitFor(() => expect(currentMainBranchWrite()).not.toBeNull());
    rememberConfirmation(mainGuard({ confirmed: true }));
    settleMainBranchWrite(true);
    await vi.waitFor(() =>
      expect(calls).toContainEqual(["set_edit_redirect", { choice: { kind: "direct" } }]),
    );
  });

  it("EDR-FR-MZNT: a cancel of the confirmation records no choice", async () => {
    await primed();
    holdEdit();
    settleEditRedirectRequest({ kind: "direct" });
    await vi.waitFor(() => expect(currentMainBranchWrite()).not.toBeNull());
    settleMainBranchWrite(false);
    await vi.waitFor(() => expect(holdEdit()).toBe(true));
    expect(calls.filter(([c]) => c === "set_edit_redirect")).toEqual([]);
    settleEditRedirectRequest(null);
    settleMainBranchWrite(false);
  });

  it("EDR-FR-JZVG: after a direct choice and a confirmation, changes apply", async () => {
    setEditRedirectForTest({ kind: "direct" });
    await primed();
    rememberConfirmation(mainGuard({ confirmed: true }));
    expect(holdEdit()).toBe(false);
  });
});
