import { describe, expect, it } from "vitest";

import { cloudHost, hostOffer, idleOffer } from "../../test/cloudHostFixtures";
import type { NeedMiss } from "../../types";
import { idleText, lostText, priceNow, stateText } from "./cloudHostText";
import { kindText, lifeText, missText, monthText, partText, stepsWith, vmNameOf } from "./needModel";

describe("the need", () => {
  it("MPU-FR-PPCD: a slider keeps a value that is between its stops", () => {
    const steps = stepsWith("memoryGb", [36, 32]);
    expect(steps.slice(steps.indexOf(32), steps.indexOf(48) + 1)).toEqual([32, 36, 48]);
  });

  it.each([
    ["cpus", 8, "8"],
    ["memoryGb", 32, "32 GB"],
    ["diskGb", 1500, "1500 GB"],
    ["diskGb", 2000, "2 TB"],
  ] as const)("MPU-FR-NHSG: %s of %i is %s", (part, value, text) => {
    expect(partText(part, value)).toBe(text);
  });

  it.each([
    ["Acme API", "acme-api-vm"],
    ["--.net--", "net-vm"],
    ["日本", "synthesis-vm"],
    [`${"a".repeat(39)}-b`, `${"a".repeat(39)}-vm`],
  ])("MPU-FR-HKZR: the project %s gives a name that a vendor accepts", (project, name) => {
    expect(vmNameOf(project)).toBe(name);
  });
});

describe("what an offer says", () => {
  it("MPU-FR-HJOP, MPU-FR-LMYG: the price that stays when nobody works", () => {
    const on = hostOffer();
    const idle = idleOffer({ architecture: "arm64" });
    expect([lifeText(on), monthText(on), kindText(on)]).toEqual([
      "Falkenstein, stays on",
      "about EUR 26/month",
      "Shared CPUs, x86, Falkenstein",
    ]);
    expect([lifeText(idle), monthText(idle), kindText(idle)]).toEqual([
      "Frankfurt, stops when idle",
      "about USD 9.5/month while stopped",
      "Dedicated CPUs, Arm, Frankfurt",
    ]);
  });

  it.each<[NeedMiss[], string]>([
    [["memory"], "Cloud has no machine with enough memory."],
    [["area", "cpus"], "Cloud has no machine with a location in this area and enough CPUs."],
    [[], "Cloud has no machine for this."],
  ])("MPU-FR-LUIU: a nearest machine that misses %j", (misses, text) => {
    const nearest = { ...hostOffer(), misses };
    expect(missText({ providerId: "a", label: "Cloud", offers: [], nearest })).toBe(text);
  });
});

describe("what a cloud host says", () => {
  const HOUR = 3_600_000;
  it.each([
    ["on", cloudHost(), "On", "USD 0.48/h", "Stops after 30 minutes"],
    ["stopped", cloudHost({ state: "stopped", stoppedAt: HOUR }), "Stopped 2 hours ago", "about USD 9.5/month", "Stops after 30 minutes"],
    ["stopped at a price that stays", cloudHost({ state: "stopped", offer: hostOffer() }), "Stopped", "EUR 0.0360/h", "Stays on"],
    ["not stopped when idle", cloudHost({ idleStop: false }), "On", "USD 0.48/h", "Stays on"],
    ["gone", cloudHost({ state: "gone" }), "Does not exist any more", "Nothing", "Stops after 30 minutes"],
  ])("RNU-FR-JOLB, RNU-FR-IXJM: %s", (_, host, state, price, idle) => {
    expect([stateText(host, 3 * HOUR), priceNow(host), idleText(host)]).toEqual([state, price, idle]);
  });

  it("RNU-FR-EVGR: names what is only on the VM", () => {
    expect(lostText({ name: "a", path: "/a", commits: 1, uncommitted: 0, records: 2, stashes: 1 })).toBe(
      "1 commit that is not pushed, 1 stash, 2 new or changed records of drafts, discussions, and runs",
    );
    expect(lostText({ name: "a", path: "/a", commits: 0, uncommitted: 3, records: 0, stashes: 0 })).toBe("3 files not committed");
  });
});
