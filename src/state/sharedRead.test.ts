import { describe, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import { listGraduationQueue } from "../api/streams";
import { resetSharedReadsForTest, sharedRead } from "./sharedRead";

describe("a read that the surfaces of a window share", () => {
  it("runs one at a time, and who asks in the meantime gets the next one", async () => {
    const ends: { resolve: (value: string) => void; reject: (reason: string) => void }[] = [];
    const read = vi.fn(() => new Promise<string>((resolve, reject) => ends.push({ resolve, reject })));
    let project = "/one";
    const shared = sharedRead(read, () => project);
    const first = shared();
    const [second, third] = [shared(), shared()];
    expect(read).toHaveBeenCalledTimes(1);

    ends[0].reject("lost");
    await expect(first).rejects.toBe("lost");
    await vi.waitFor(() => expect(read).toHaveBeenCalledTimes(2));
    const fourth = shared();
    ends[1].resolve("new");
    expect(await Promise.all([second, third])).toEqual(["new", "new"]);
    await vi.waitFor(() => expect(read).toHaveBeenCalledTimes(3));
    ends[2].resolve("newer");
    expect(await fourth).toBe("newer");

    // With no read on its way, the next one starts at once.
    void shared();
    expect(read).toHaveBeenCalledTimes(4);

    // A read that waits for its turn does not start in a later test.
    const late = shared();
    resetSharedReadsForTest();
    ends[3].resolve("old");
    expect(await late).toBe("old");
    expect(read).toHaveBeenCalledTimes(4);

    // The next project of the window does not wait for the read of this one.
    const [open, waits] = [shared(), shared()];
    project = "/two";
    void shared();
    expect(read).toHaveBeenCalledTimes(6);
    ends[4].resolve("one");
    expect(await Promise.all([open, waits])).toEqual(["one", "one"]);
    expect(read).toHaveBeenCalledTimes(6);
  });

  it("the run queue is such a read", () => {
    invoke.mockReturnValue(new Promise(() => {}));
    void listGraduationQueue();
    void listGraduationQueue();
    expect(invoke.mock.calls.map(([cmd]) => cmd)).toEqual(["list_graduation_queue"]);
  });
});
