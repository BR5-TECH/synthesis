// CTA-FR-ESAQ: a turn that a failed stop puts back takes its old place.
import { describe, expect, it } from "vitest";
import { followerOf, withTurnRestored } from "./turnOrder";

const t = (id: string, startedAt: string) => ({ id, startedAt });

describe("withTurnRestored (CTA-FR-ESAQ)", () => {
  it("CTA-FR-ESAQ: the turn goes before the first turn that started after it", () => {
    const list = [t("a", "2026-01-01T00:00:00Z"), t("c", "2026-01-01T00:02:00Z")];
    expect(withTurnRestored(list, t("b", "2026-01-01T00:01:00Z")).map((x) => x.id)).toEqual(["a", "b", "c"]);
  });

  it("CTA-FR-ESAQ: the turn goes first when every other turn started after it", () => {
    const list = [t("b", "2026-01-01T00:01:00Z")];
    expect(withTurnRestored(list, t("a", "2026-01-01T00:00:00Z")).map((x) => x.id)).toEqual(["a", "b"]);
  });

  it("CTA-FR-ESAQ: the turn goes last when it started last, or into an empty list", () => {
    const list = [t("a", "2026-01-01T00:00:00Z")];
    expect(withTurnRestored(list, t("b", "2026-01-01T00:01:00Z")).map((x) => x.id)).toEqual(["a", "b"]);
    expect(withTurnRestored([], t("a", "2026-01-01T00:00:00Z")).map((x) => x.id)).toEqual(["a"]);
  });

  it("CTA-FR-ESAQ: with no follower, a turn with the same start time as another goes after it", () => {
    const list = [t("a", "2026-01-01T00:00:00Z"), t("c", "2026-01-01T00:02:00Z")];
    expect(withTurnRestored(list, t("b", "2026-01-01T00:00:00Z")).map((x) => x.id)).toEqual(["a", "b", "c"]);
  });

  it("CTA-FR-ESAQ: two turns that started in the same second keep their order through the follower", () => {
    const same = "2026-01-01T00:00:00Z";
    const before = [t("arch", same), t("dev", same)];
    const follower = followerOf(before, "arch");
    expect(follower).toBe("dev");
    const after = before.filter((x) => x.id !== "arch");
    expect(withTurnRestored(after, t("arch", same), follower).map((x) => x.id)).toEqual(["arch", "dev"]);
  });

  it("CTA-FR-ESAQ: a follower that is gone falls back to the start times", () => {
    const list = [t("a", "2026-01-01T00:00:00Z"), t("c", "2026-01-01T00:02:00Z")];
    expect(withTurnRestored(list, t("b", "2026-01-01T00:01:00Z"), "gone").map((x) => x.id)).toEqual(["a", "b", "c"]);
  });

  it("CTA-FR-ESAQ: the last turn and a turn not in the list have no follower", () => {
    const list = [t("a", "2026-01-01T00:00:00Z"), t("b", "2026-01-01T00:00:00Z")];
    expect(followerOf(list, "b")).toBeNull();
    expect(followerOf(list, "x")).toBeNull();
  });

  it("CTA-FR-ESAQ: a turn that is already in the list changes nothing", () => {
    const list = [t("a", "2026-01-01T00:00:00Z")];
    expect(withTurnRestored(list, t("a", "2026-01-01T00:05:00Z"))).toBe(list);
  });
});
