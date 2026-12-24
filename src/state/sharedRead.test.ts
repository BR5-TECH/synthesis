import { beforeEach, describe, expect, it, vi } from "vitest";

import { resetSharedReadsForTest, sharedRead } from "./sharedRead";

beforeEach(resetSharedReadsForTest);

describe("a read that the surfaces of a window share", () => {
  it("GRU-FR-QKSY, GRD-FR-EFAU: runs one at a time, and who asks in the meantime gets the next one", async () => {
    const ends: { resolve: (value: string) => void; reject: (reason: string) => void }[] = [];
    const read = vi.fn(() => new Promise<string>((resolve, reject) => ends.push({ resolve, reject })));
    const shared = sharedRead(read);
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
  });
});
