import { describe, expect, it } from "vitest";

import { dayLabel } from "./dayLabel";

// The instants are local, so the rows hold in each time zone.
const now = new Date(2026, 11, 26, 0, 30);

describe("dayLabel", () => {
  it.each([
    ["the same day", new Date(2026, 11, 26, 0, 5), /^Today$/],
    ["35 minutes before, on the day before", new Date(2026, 11, 25, 23, 55), /^Yesterday$/],
    ["this year", new Date(2026, 2, 3, 12), /^(?!.*2026).*3/],
    ["another year", new Date(2025, 2, 3, 12), /2025/],
  ])("SCH-FR-WAPP: %s", (_name, at, expected) => {
    expect(dayLabel(at.toISOString(), now)).toMatch(expected);
  });
});
